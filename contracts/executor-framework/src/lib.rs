//! 执行器框架核心合约
//! 
//! 负责管理执行器的注册、任务分发、状态跟踪等核心功能。

use cosmwasm_std::{
    entry_point, to_binary, Binary, Deps, DepsMut, Env, MessageInfo, Response, StdResult,
    Addr, Timestamp, WasmMsg, CosmosMsg, SubMsg, Reply, SubMsgResponse, SubMsgResult
};
use cosmwasm_schema::{cw_serde, QueryResponses};
use cw_storage_plus::{Map, Item};
use executor_interface::{
    ExecutorInfo, ExecutionTask, ExecutionResult, ExecutorStatus, ExecutorStats,
    ExecutorExecuteMsg, ExecutorQueryMsg, ExecutorError
};

// 版本信息
const CONTRACT_NAME: &str = "crates.io:executor-framework";
const CONTRACT_VERSION: &str = env!("CARGO_PKG_VERSION");

// 存储结构
const EXECUTORS: Map<String, ExecutorInfo> = Map::new("executors");
const TASKS: Map<String, ExecutionTask> = Map::new("tasks");
const EXECUTION_RESULTS: Map<String, ExecutionResult> = Map::new("execution_results");
const FRAMEWORK_CONFIG: Item<FrameworkConfig> = Item::new("framework_config");
const TASK_QUEUE: Map<String, Vec<String>> = Map::new("task_queue"); // phase -> task_ids

#[cw_serde]
pub struct FrameworkConfig {
    pub admin: String,
    pub paused: bool,
    pub max_executors: u32,
    pub max_tasks_per_executor: u32,
    pub task_timeout: u64, // 任务超时时间（秒）
    pub max_retries: u32,
}

#[cw_serde]
pub struct InstantiateMsg {
    pub admin: String,
    pub max_executors: Option<u32>,
    pub max_tasks_per_executor: Option<u32>,
    pub task_timeout: Option<u64>,
    pub max_retries: Option<u32>,
}

#[entry_point]
pub fn instantiate(
    deps: DepsMut,
    _env: Env,
    info: MessageInfo,
    msg: InstantiateMsg,
) -> StdResult<Response> {
    let config = FrameworkConfig {
        admin: msg.admin,
        paused: false,
        max_executors: msg.max_executors.unwrap_or(100),
        max_tasks_per_executor: msg.max_tasks_per_executor.unwrap_or(1000),
        task_timeout: msg.task_timeout.unwrap_or(3600), // 1小时
        max_retries: msg.max_retries.unwrap_or(3),
    };
    
    FRAMEWORK_CONFIG.save(deps.storage, &config)?;
    
    Ok(Response::new()
        .add_attribute("method", "instantiate")
        .add_attribute("admin", config.admin))
}

#[entry_point]
pub fn execute(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    msg: ExecutorExecuteMsg,
) -> StdResult<Response> {
    let config = FRAMEWORK_CONFIG.load(deps.storage)?;
    
    // 检查合约是否暂停
    if config.paused {
        return Err(ExecutorError::ExecutorPaused.into());
    }
    
    match msg {
        ExecutorExecuteMsg::ExecuteTask {
            task_id,
            token_id,
            payload,
            priority,
            deadline,
        } => {
            execute_task(deps, env, info, task_id, token_id, payload, priority, deadline, &config)
        }
        ExecutorExecuteMsg::PauseExecutor {} => {
            execute_pause_executor(deps, env, info, &config)
        }
        ExecutorExecuteMsg::ResumeExecutor {} => {
            execute_resume_executor(deps, env, info, &config)
        }
        ExecutorExecuteMsg::UpdateConfig {
            max_retries,
            timeout,
            capabilities,
        } => {
            execute_update_config(deps, env, info, max_retries, timeout, capabilities, &config)
        }
        ExecutorExecuteMsg::RegisterExecutor {
            registry_addr,
            phase,
            capabilities,
        } => {
            execute_register_executor(deps, env, info, registry_addr, phase, capabilities, &config)
        }
        ExecutorExecuteMsg::CancelTask { task_id, reason } => {
            execute_cancel_task(deps, env, info, task_id, reason, &config)
        }
        ExecutorExecuteMsg::RetryTask { task_id } => {
            execute_retry_task(deps, env, info, task_id, &config)
        }
    }
}

#[entry_point]
pub fn query(deps: Deps, _env: Env, msg: ExecutorQueryMsg) -> StdResult<Binary> {
    match msg {
        ExecutorQueryMsg::GetExecutorInfo {} => {
            to_binary(&query_executor_info(deps)?)
        }
        ExecutorQueryMsg::GetTask { task_id } => {
            to_binary(&query_task(deps, task_id)?)
        }
        ExecutorQueryMsg::GetExecutionResult { task_id } => {
            to_binary(&query_execution_result(deps, task_id)?)
        }
        ExecutorQueryMsg::GetAllTasks { start_after, limit } => {
            to_binary(&query_all_tasks(deps, start_after, limit)?)
        }
        ExecutorQueryMsg::GetPendingTasks {} => {
            to_binary(&query_pending_tasks(deps)?)
        }
        ExecutorQueryMsg::GetExecutorStats {} => {
            to_binary(&query_executor_stats(deps)?)
        }
    }
}

#[entry_point]
pub fn reply(deps: DepsMut, _env: Env, msg: Reply) -> StdResult<Response> {
    match msg.id {
        1 => handle_task_execution_reply(deps, msg),
        _ => Err(cosmwasm_std::StdError::generic_err("Unknown reply ID")),
    }
}

// 执行函数实现
fn execute_task(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    task_id: String,
    token_id: String,
    payload: Binary,
    priority: Option<u32>,
    deadline: Option<Timestamp>,
    config: &FrameworkConfig,
) -> StdResult<Response> {
    // 检查任务是否已存在
    if TASKS.has(deps.storage, &task_id) {
        return Err(ExecutorError::TaskAlreadyExists.into());
    }
    
    // 创建任务
    let task = ExecutionTask {
        task_id: task_id.clone(),
        token_id,
        phase: "unknown".to_string(), // 将在分发时确定
        payload,
        priority: priority.unwrap_or(0),
        created_at: env.block.time,
        deadline,
        retry_count: 0,
        max_retries: config.max_retries,
    };
    
    // 保存任务
    TASKS.save(deps.storage, &task_id, &task)?;
    
    // 添加到任务队列
    let mut queue = TASK_QUEUE.load(deps.storage, "pending").unwrap_or_default();
    queue.push(task_id.clone());
    TASK_QUEUE.save(deps.storage, "pending", &queue)?;
    
    Ok(Response::new()
        .add_attribute("method", "execute_task")
        .add_attribute("task_id", task_id))
}

fn execute_pause_executor(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    config: &FrameworkConfig,
) -> StdResult<Response> {
    // 检查权限
    if info.sender != config.admin {
        return Err(ExecutorError::Unauthorized.into());
    }
    
    // 更新配置
    let mut new_config = config.clone();
    new_config.paused = true;
    FRAMEWORK_CONFIG.save(deps.storage, &new_config)?;
    
    Ok(Response::new().add_attribute("method", "pause_executor"))
}

fn execute_resume_executor(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    config: &FrameworkConfig,
) -> StdResult<Response> {
    // 检查权限
    if info.sender != config.admin {
        return Err(ExecutorError::Unauthorized.into());
    }
    
    // 更新配置
    let mut new_config = config.clone();
    new_config.paused = false;
    FRAMEWORK_CONFIG.save(deps.storage, &new_config)?;
    
    Ok(Response::new().add_attribute("method", "resume_executor"))
}

fn execute_update_config(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    max_retries: Option<u32>,
    timeout: Option<u64>,
    capabilities: Option<Vec<String>>,
    config: &FrameworkConfig,
) -> StdResult<Response> {
    // 检查权限
    if info.sender != config.admin {
        return Err(ExecutorError::Unauthorized.into());
    }
    
    // 更新配置
    let mut new_config = config.clone();
    if let Some(retries) = max_retries {
        new_config.max_retries = retries;
    }
    if let Some(timeout_sec) = timeout {
        new_config.task_timeout = timeout_sec;
    }
    
    FRAMEWORK_CONFIG.save(deps.storage, &new_config)?;
    
    Ok(Response::new().add_attribute("method", "update_config"))
}

fn execute_register_executor(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    registry_addr: String,
    phase: String,
    capabilities: Vec<String>,
    config: &FrameworkConfig,
) -> StdResult<Response> {
    // 检查权限
    if info.sender != config.admin {
        return Err(ExecutorError::Unauthorized.into());
    }
    
    // 检查执行器数量限制
    let current_count = EXECUTORS
        .range(deps.storage, None, None, cosmwasm_std::Order::Ascending)
        .count() as u32;
    
    if current_count >= config.max_executors {
        return Err(ExecutorError::InvalidParameter.into());
    }
    
    // 创建执行器信息
    let executor_id = format!("executor_{}_{}", phase, env.block.time.seconds());
    let executor_info = ExecutorInfo {
        executor_id: executor_id.clone(),
        phase,
        executor_type: "phase_executor".to_string(),
        status: ExecutorStatus::Idle,
        created_at: env.block.time,
        updated_at: env.block.time,
        version: "1.0.0".to_string(),
        capabilities,
    };
    
    // 保存执行器信息
    EXECUTORS.save(deps.storage, &executor_id, &executor_info)?;
    
    // 注册到执行器注册表
    let register_msg = WasmMsg::Execute {
        contract_addr: registry_addr,
        msg: Binary::from(format!(r#"{{"register_executor": {{"executor_id": "{}", "phase": "{}", "capabilities": {:?}}}}}"#, 
            executor_id, executor_info.phase, executor_info.capabilities).as_bytes()),
        funds: vec![],
    };
    
    Ok(Response::new()
        .add_message(register_msg)
        .add_attribute("method", "register_executor")
        .add_attribute("executor_id", executor_id))
}

fn execute_cancel_task(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    task_id: String,
    reason: String,
    config: &FrameworkConfig,
) -> StdResult<Response> {
    // 检查权限
    if info.sender != config.admin {
        return Err(ExecutorError::Unauthorized.into());
    }
    
    // 获取任务
    let mut task = TASKS.load(deps.storage, &task_id)
        .map_err(|_| ExecutorError::TaskNotFound.into())?;
    
    // 检查任务状态
    if matches!(task.retry_count, count if count >= task.max_retries) {
        return Err(ExecutorError::MaxRetriesExceeded.into());
    }
    
    // 从队列中移除
    let mut queue = TASK_QUEUE.load(deps.storage, "pending").unwrap_or_default();
    queue.retain(|id| id != &task_id);
    TASK_QUEUE.save(deps.storage, "pending", &queue)?;
    
    // 创建取消结果
    let result = ExecutionResult {
        task_id: task_id.clone(),
        executor_id: "system".to_string(),
        status: ExecutorStatus::Failed,
        result_data: None,
        error_message: Some(format!("Task cancelled: {}", reason)),
        execution_time: 0,
        gas_used: 0,
        created_at: env.block.time,
    };
    
    EXECUTION_RESULTS.save(deps.storage, &task_id, &result)?;
    
    Ok(Response::new()
        .add_attribute("method", "cancel_task")
        .add_attribute("task_id", task_id)
        .add_attribute("reason", reason))
}

fn execute_retry_task(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    task_id: String,
    config: &FrameworkConfig,
) -> StdResult<Response> {
    // 检查权限
    if info.sender != config.admin {
        return Err(ExecutorError::Unauthorized.into());
    }
    
    // 获取任务
    let mut task = TASKS.load(deps.storage, &task_id)
        .map_err(|_| ExecutorError::TaskNotFound.into())?;
    
    // 检查重试次数
    if task.retry_count >= task.max_retries {
        return Err(ExecutorError::MaxRetriesExceeded.into());
    }
    
    // 增加重试次数
    task.retry_count += 1;
    TASKS.save(deps.storage, &task_id, &task)?;
    
    // 重新添加到队列
    let mut queue = TASK_QUEUE.load(deps.storage, "pending").unwrap_or_default();
    queue.push(task_id.clone());
    TASK_QUEUE.save(deps.storage, "pending", &queue)?;
    
    Ok(Response::new()
        .add_attribute("method", "retry_task")
        .add_attribute("task_id", task_id)
        .add_attribute("retry_count", task.retry_count.to_string()))
}

// 查询函数实现
fn query_executor_info(deps: Deps) -> StdResult<ExecutorInfo> {
    // 这里应该返回当前执行器的信息
    // 简化实现，返回默认信息
    Ok(ExecutorInfo {
        executor_id: "default".to_string(),
        phase: "unknown".to_string(),
        executor_type: "framework".to_string(),
        status: ExecutorStatus::Idle,
        created_at: cosmwasm_std::Timestamp::from_seconds(0),
        updated_at: cosmwasm_std::Timestamp::from_seconds(0),
        version: "1.0.0".to_string(),
        capabilities: vec!["task_management".to_string()],
    })
}

fn query_task(deps: Deps, task_id: String) -> StdResult<ExecutionTask> {
    TASKS.load(deps.storage, &task_id)
        .map_err(|_| ExecutorError::TaskNotFound.into())
}

fn query_execution_result(deps: Deps, task_id: String) -> StdResult<ExecutionResult> {
    EXECUTION_RESULTS.load(deps.storage, &task_id)
        .map_err(|_| ExecutorError::TaskNotFound.into())
}

fn query_all_tasks(
    deps: Deps,
    start_after: Option<String>,
    limit: Option<u32>,
) -> StdResult<Vec<ExecutionTask>> {
    let limit = limit.unwrap_or(30).min(30) as usize;
    let start = start_after.map(|s| cosmwasm_std::Bound::ExclusiveRaw(s.into()));
    
    let mut tasks = Vec::new();
    for result in TASKS.range(deps.storage, start, None, cosmwasm_std::Order::Ascending)
        .take(limit)
    {
        let (_, task) = result?;
        tasks.push(task);
    }
    
    Ok(tasks)
}

fn query_pending_tasks(deps: Deps) -> StdResult<Vec<ExecutionTask>> {
    let queue = TASK_QUEUE.load(deps.storage, "pending").unwrap_or_default();
    let mut tasks = Vec::new();
    
    for task_id in queue {
        if let Ok(task) = TASKS.load(deps.storage, &task_id) {
            tasks.push(task);
        }
    }
    
    Ok(tasks)
}

fn query_executor_stats(deps: Deps) -> StdResult<ExecutorStats> {
    let mut total_tasks = 0u64;
    let mut completed_tasks = 0u64;
    let mut failed_tasks = 0u64;
    let mut pending_tasks = 0u64;
    let mut total_execution_time = 0u64;
    
    // 统计任务
    for result in TASKS.range(deps.storage, None, None, cosmwasm_std::Order::Ascending) {
        let (_, task) = result?;
        total_tasks += 1;
        
        if let Ok(execution_result) = EXECUTION_RESULTS.load(deps.storage, &task.task_id) {
            match execution_result.status {
                ExecutorStatus::Completed => {
                    completed_tasks += 1;
                    total_execution_time += execution_result.execution_time;
                }
                ExecutorStatus::Failed => failed_tasks += 1,
                _ => pending_tasks += 1,
            }
        } else {
            pending_tasks += 1;
        }
    }
    
    let success_rate = if total_tasks > 0 {
        completed_tasks as f64 / total_tasks as f64
    } else {
        0.0
    };
    
    let average_execution_time = if completed_tasks > 0 {
        total_execution_time / completed_tasks
    } else {
        0
    };
    
    Ok(ExecutorStats {
        total_tasks,
        completed_tasks,
        failed_tasks,
        pending_tasks,
        total_execution_time,
        average_execution_time,
        success_rate,
    })
}

// 回复处理
fn handle_task_execution_reply(
    deps: DepsMut,
    msg: Reply,
) -> StdResult<Response> {
    match msg.result {
        SubMsgResult::Ok(SubMsgResponse { data: Some(data), .. }) => {
            // 处理成功的任务执行回复
            Ok(Response::new()
                .add_attribute("method", "handle_task_execution_reply")
                .add_attribute("result", "success")
                .set_data(data))
        }
        SubMsgResult::Ok(SubMsgResponse { data: None, .. }) => {
            // 处理成功的任务执行回复（无数据）
            Ok(Response::new()
                .add_attribute("method", "handle_task_execution_reply")
                .add_attribute("result", "success"))
        }
        SubMsgResult::Err(err) => {
            // 处理失败的任务执行回复
            Err(cosmwasm_std::StdError::generic_err(format!("Task execution failed: {}", err)))
        }
    }
}

impl Clone for FrameworkConfig {
    fn clone(&self) -> Self {
        FrameworkConfig {
            admin: self.admin.clone(),
            paused: self.paused,
            max_executors: self.max_executors,
            max_tasks_per_executor: self.max_tasks_per_executor,
            task_timeout: self.task_timeout,
            max_retries: self.max_retries,
        }
    }
}

impl From<ExecutorError> for cosmwasm_std::StdError {
    fn from(err: ExecutorError) -> Self {
        cosmwasm_std::StdError::generic_err(err.to_string())
    }
}
