//! Proposed阶段执行器
//! 
//! 负责处理问题在Proposed阶段的所有操作，包括：
//! - 问题验证和初始化
//! - 参与者注册
//! - 基础信息设置
//! - 状态转换到Active阶段

use cosmwasm_std::{
    entry_point, to_binary, Binary, Deps, DepsMut, Env, MessageInfo, Response, StdResult,
    Addr, Timestamp, WasmMsg, CosmosMsg
};
use cosmwasm_schema::{cw_serde, QueryResponses};
use cw_storage_plus::{Map, Item};
use executor_interface::{
    ExecutorInfo, ExecutionTask, ExecutionResult, ExecutorStatus, PhaseInfo, PhaseStatus,
    PhaseExecutorMsg, PhaseExecutorQueryMsg, ExecutorError
};

// 版本信息
const CONTRACT_NAME: &str = "crates.io:proposed-executor";
const CONTRACT_VERSION: &str = env!("CARGO_PKG_VERSION");

// 存储结构
const PHASE_INFO: Item<PhaseInfo> = Item::new("phase_info");
const QUESTION_STATUS: Map<String, QuestionProposedStatus> = Map::new("question_status");
const EXECUTOR_CONFIG: Item<ExecutorConfig> = Item::new("executor_config");

#[cw_serde]
pub struct QuestionProposedStatus {
    pub token_id: String,
    pub question_id: String,
    pub title: String,
    pub description: String,
    pub owner: String,
    pub participants: Vec<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub validation_passed: bool,
    pub ready_for_active: bool,
}

#[cw_serde]
pub struct ExecutorConfig {
    pub admin: String,
    pub paused: bool,
    pub max_participants: u32,
    pub validation_required: bool,
}

#[cw_serde]
pub struct InstantiateMsg {
    pub admin: String,
    pub max_participants: Option<u32>,
    pub validation_required: Option<bool>,
}

#[entry_point]
pub fn instantiate(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: InstantiateMsg,
) -> StdResult<Response> {
    let config = ExecutorConfig {
        admin: msg.admin,
        paused: false,
        max_participants: msg.max_participants.unwrap_or(1000),
        validation_required: msg.validation_required.unwrap_or(true),
    };
    
    let phase_info = PhaseInfo {
        phase: "Proposed".to_string(),
        name: "问题提出阶段".to_string(),
        description: "处理问题的初始提出、验证和参与者注册".to_string(),
        order: 1,
        required_capabilities: vec![
            "question_validation".to_string(),
            "participant_registration".to_string(),
            "basic_setup".to_string(),
        ],
        estimated_duration: 3600, // 1小时
        dependencies: vec![],
    };
    
    EXECUTOR_CONFIG.save(deps.storage, &config)?;
    PHASE_INFO.save(deps.storage, &phase_info)?;
    
    Ok(Response::new()
        .add_attribute("method", "instantiate")
        .add_attribute("phase", "Proposed")
        .add_attribute("admin", config.admin))
}

#[entry_point]
pub fn execute(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    msg: PhaseExecutorMsg,
) -> StdResult<Response> {
    let config = EXECUTOR_CONFIG.load(deps.storage)?;
    
    // 检查合约是否暂停
    if config.paused {
        return Err(ExecutorError::ExecutorPaused.into());
    }
    
    match msg {
        PhaseExecutorMsg::HandleStateTransition {
            token_id,
            from_state,
            to_state,
            payload,
        } => {
            handle_state_transition(deps, env, info, token_id, from_state, to_state, payload, &config)
        }
        PhaseExecutorMsg::ExecutePhaseLogic {
            token_id,
            phase,
            payload,
        } => {
            execute_phase_logic(deps, env, info, token_id, phase, payload, &config)
        }
        PhaseExecutorMsg::ValidatePhaseCompletion {
            token_id,
            phase,
        } => {
            validate_phase_completion(deps, env, info, token_id, phase, &config)
        }
        PhaseExecutorMsg::RollbackPhase {
            token_id,
            phase,
            reason,
        } => {
            rollback_phase(deps, env, info, token_id, phase, reason, &config)
        }
    }
}

#[entry_point]
pub fn query(deps: Deps, _env: Env, msg: PhaseExecutorQueryMsg) -> StdResult<Binary> {
    match msg {
        PhaseExecutorQueryMsg::GetPhaseInfo { phase } => {
            to_binary(&query_phase_info(deps, phase)?)
        }
        PhaseExecutorQueryMsg::GetPhaseStatus { token_id, phase } => {
            to_binary(&query_phase_status(deps, token_id, phase)?)
        }
        PhaseExecutorQueryMsg::GetPhaseHistory { token_id } => {
            to_binary(&query_phase_history(deps, token_id)?)
        }
        PhaseExecutorQueryMsg::GetPhaseStats { phase } => {
            to_binary(&query_phase_stats(deps, phase)?)
        }
    }
}

// 执行函数实现
fn handle_state_transition(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    token_id: String,
    from_state: String,
    to_state: String,
    payload: Binary,
    config: &ExecutorConfig,
) -> StdResult<Response> {
    // 检查权限
    if info.sender != config.admin {
        return Err(ExecutorError::Unauthorized.into());
    }
    
    // 验证状态转换
    if from_state != "Unknown" || to_state != "Proposed" {
        return Err(ExecutorError::PhaseNotSupported.into());
    }
    
    // 解析payload获取问题信息
    let question_data: QuestionProposedStatus = serde_json::from_slice(&payload)
        .map_err(|_| ExecutorError::InvalidParameter.into())?;
    
    // 验证问题数据
    if question_data.token_id != token_id {
        return Err(ExecutorError::InvalidParameter.into());
    }
    
    // 保存问题状态
    QUESTION_STATUS.save(deps.storage, &token_id, &question_data)?;
    
    // 记录状态转换历史
    record_phase_history(deps.storage, &token_id, "Proposed", "state_transition", "success", None)?;
    
    Ok(Response::new()
        .add_attribute("method", "handle_state_transition")
        .add_attribute("token_id", token_id)
        .add_attribute("from_state", from_state)
        .add_attribute("to_state", to_state))
}

fn execute_phase_logic(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    token_id: String,
    phase: String,
    payload: Binary,
    config: &ExecutorConfig,
) -> StdResult<Response> {
    // 检查权限
    if info.sender != config.admin {
        return Err(ExecutorError::Unauthorized.into());
    }
    
    // 验证阶段
    if phase != "Proposed" {
        return Err(ExecutorError::PhaseNotSupported.into());
    }
    
    // 获取问题状态
    let mut question_status = QUESTION_STATUS.load(deps.storage, &token_id)
        .map_err(|_| ExecutorError::TaskNotFound.into())?;
    
    // 解析payload获取操作类型
    let operation: String = serde_json::from_slice(&payload)
        .map_err(|_| ExecutorError::InvalidParameter.into())?;
    
    match operation.as_str() {
        "validate_question" => {
            validate_question(deps, env, &mut question_status, &config)?;
        }
        "register_participant" => {
            register_participant(deps, env, &mut question_status, &payload, &config)?;
        }
        "setup_basic_info" => {
            setup_basic_info(deps, env, &mut question_status, &payload, &config)?;
        }
        "prepare_for_active" => {
            prepare_for_active(deps, env, &mut question_status, &config)?;
        }
        _ => {
            return Err(ExecutorError::InvalidParameter.into());
        }
    }
    
    // 更新问题状态
    question_status.updated_at = env.block.time;
    QUESTION_STATUS.save(deps.storage, &token_id, &question_status)?;
    
    // 记录操作历史
    record_phase_history(deps.storage, &token_id, "Proposed", &operation, "success", None)?;
    
    Ok(Response::new()
        .add_attribute("method", "execute_phase_logic")
        .add_attribute("token_id", token_id)
        .add_attribute("operation", operation))
}

fn validate_phase_completion(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    token_id: String,
    phase: String,
    config: &ExecutorConfig,
) -> StdResult<Response> {
    // 检查权限
    if info.sender != config.admin {
        return Err(ExecutorError::Unauthorized.into());
    }
    
    // 验证阶段
    if phase != "Proposed" {
        return Err(ExecutorError::PhaseNotSupported.into());
    }
    
    // 获取问题状态
    let question_status = QUESTION_STATUS.load(deps.storage, &token_id)
        .map_err(|_| ExecutorError::TaskNotFound.into())?;
    
    // 检查完成条件
    let is_complete = question_status.validation_passed && 
                     question_status.ready_for_active &&
                     !question_status.participants.is_empty();
    
    // 记录验证结果
    record_phase_history(
        deps.storage, 
        &token_id, 
        "Proposed", 
        "validate_completion", 
        if is_complete { "success" } else { "incomplete" },
        None
    )?;
    
    Ok(Response::new()
        .add_attribute("method", "validate_phase_completion")
        .add_attribute("token_id", token_id)
        .add_attribute("is_complete", is_complete.to_string()))
}

fn rollback_phase(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    token_id: String,
    phase: String,
    reason: String,
    config: &ExecutorConfig,
) -> StdResult<Response> {
    // 检查权限
    if info.sender != config.admin {
        return Err(ExecutorError::Unauthorized.into());
    }
    
    // 验证阶段
    if phase != "Proposed" {
        return Err(ExecutorError::PhaseNotSupported.into());
    }
    
    // 获取问题状态
    let mut question_status = QUESTION_STATUS.load(deps.storage, &token_id)
        .map_err(|_| ExecutorError::TaskNotFound.into())?;
    
    // 重置状态
    question_status.validation_passed = false;
    question_status.ready_for_active = false;
    question_status.updated_at = env.block.time;
    
    // 保存状态
    QUESTION_STATUS.save(deps.storage, &token_id, &question_status)?;
    
    // 记录回滚历史
    record_phase_history(deps.storage, &token_id, "Proposed", "rollback", "success", Some(&reason))?;
    
    Ok(Response::new()
        .add_attribute("method", "rollback_phase")
        .add_attribute("token_id", token_id)
        .add_attribute("reason", reason))
}

// 辅助函数实现
fn validate_question(
    deps: DepsMut,
    env: Env,
    question_status: &mut QuestionProposedStatus,
    config: &ExecutorConfig,
) -> StdResult<()> {
    // 基础验证
    if question_status.title.is_empty() {
        return Err(ExecutorError::InvalidParameter.into());
    }
    
    if question_status.description.is_empty() {
        return Err(ExecutorError::InvalidParameter.into());
    }
    
    if question_status.owner.is_empty() {
        return Err(ExecutorError::InvalidParameter.into());
    }
    
    // 设置验证通过
    question_status.validation_passed = true;
    question_status.updated_at = env.block.time;
    
    Ok(())
}

fn register_participant(
    deps: DepsMut,
    env: Env,
    question_status: &mut QuestionProposedStatus,
    payload: &Binary,
    config: &ExecutorConfig,
) -> StdResult<()> {
    // 解析参与者信息
    let participant: String = serde_json::from_slice(payload)
        .map_err(|_| ExecutorError::InvalidParameter.into())?;
    
    // 检查参与者数量限制
    if question_status.participants.len() as u32 >= config.max_participants {
        return Err(ExecutorError::InvalidParameter.into());
    }
    
    // 检查参与者是否已存在
    if question_status.participants.contains(&participant) {
        return Err(ExecutorError::InvalidParameter.into());
    }
    
    // 添加参与者
    question_status.participants.push(participant);
    question_status.updated_at = env.block.time;
    
    Ok(())
}

fn setup_basic_info(
    deps: DepsMut,
    env: Env,
    question_status: &mut QuestionProposedStatus,
    payload: &Binary,
    config: &ExecutorConfig,
) -> StdResult<()> {
    // 解析基础信息
    let basic_info: serde_json::Value = serde_json::from_slice(payload)
        .map_err(|_| ExecutorError::InvalidParameter.into())?;
    
    // 更新基础信息
    if let Some(title) = basic_info.get("title").and_then(|v| v.as_str()) {
        question_status.title = title.to_string();
    }
    
    if let Some(description) = basic_info.get("description").and_then(|v| v.as_str()) {
        question_status.description = description.to_string();
    }
    
    question_status.updated_at = env.block.time;
    
    Ok(())
}

fn prepare_for_active(
    deps: DepsMut,
    env: Env,
    question_status: &mut QuestionProposedStatus,
    config: &ExecutorConfig,
) -> StdResult<()> {
    // 检查前置条件
    if !question_status.validation_passed {
        return Err(ExecutorError::DependencyNotMet.into());
    }
    
    if question_status.participants.is_empty() {
        return Err(ExecutorError::DependencyNotMet.into());
    }
    
    // 设置准备完成
    question_status.ready_for_active = true;
    question_status.updated_at = env.block.time;
    
    Ok(())
}

fn record_phase_history(
    storage: &mut dyn cosmwasm_std::Storage,
    token_id: &str,
    phase: &str,
    action: &str,
    result: &str,
    error: Option<&str>,
) -> StdResult<()> {
    // 这里应该实现历史记录功能
    // 简化实现，只记录日志
    Ok(())
}

// 查询函数实现
fn query_phase_info(deps: Deps, phase: String) -> StdResult<PhaseInfo> {
    if phase != "Proposed" {
        return Err(ExecutorError::PhaseNotSupported.into());
    }
    
    PHASE_INFO.load(deps.storage)
}

fn query_phase_status(deps: Deps, token_id: String, phase: String) -> StdResult<PhaseStatus> {
    if phase != "Proposed" {
        return Err(ExecutorError::PhaseNotSupported.into());
    }
    
    let question_status = QUESTION_STATUS.load(deps.storage, &token_id)
        .map_err(|_| ExecutorError::TaskNotFound.into())?;
    
    let status = if question_status.ready_for_active {
        ExecutorStatus::Completed
    } else if question_status.validation_passed {
        ExecutorStatus::Executing
    } else {
        ExecutorStatus::Idle
    };
    
    Ok(PhaseStatus {
        token_id,
        phase,
        status,
        started_at: Some(question_status.created_at),
        completed_at: if question_status.ready_for_active { Some(question_status.updated_at) } else { None },
        progress: if question_status.ready_for_active { 1.0 } else { 0.5 },
        error_message: None,
    })
}

fn query_phase_history(deps: Deps, token_id: String) -> StdResult<Vec<executor_interface::PhaseHistory>> {
    // 简化实现，返回空历史
    Ok(vec![])
}

fn query_phase_stats(deps: Deps, phase: String) -> StdResult<executor_interface::PhaseStats> {
    if phase != "Proposed" {
        return Err(ExecutorError::PhaseNotSupported.into());
    }
    
    // 统计Proposed阶段的问题数量
    let mut total_executions = 0u64;
    let mut successful_executions = 0u64;
    
    for result in QUESTION_STATUS.range(deps.storage, None, None, cosmwasm_std::Order::Ascending) {
        let (_, question_status) = result?;
        total_executions += 1;
        if question_status.ready_for_active {
            successful_executions += 1;
        }
    }
    
    let success_rate = if total_executions > 0 {
        successful_executions as f64 / total_executions as f64
    } else {
        0.0
    };
    
    Ok(executor_interface::PhaseStats {
        phase,
        total_executions,
        successful_executions,
        failed_executions: total_executions - successful_executions,
        average_duration: 3600, // 1小时
        success_rate,
    })
}

impl From<ExecutorError> for cosmwasm_std::StdError {
    fn from(err: ExecutorError) -> Self {
        cosmwasm_std::StdError::generic_err(err.to_string())
    }
}
