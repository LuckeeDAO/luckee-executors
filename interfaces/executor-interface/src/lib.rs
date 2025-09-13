//! Executor 标准接口定义
//! 
//! 定义了执行器的标准接口，包括执行消息、查询响应和数据结构。
//! 所有执行器都应该实现这些接口以确保互操作性。

use cosmwasm_schema::{cw_serde, QueryResponses};
use cosmwasm_std::{Addr, Uint128, Timestamp, Binary};

/// 执行器状态
#[cw_serde]
pub enum ExecutorStatus {
    /// 空闲
    Idle,
    /// 执行中
    Executing,
    /// 已完成
    Completed,
    /// 失败
    Failed,
    /// 暂停
    Paused,
}

/// 执行器信息
#[cw_serde]
pub struct ExecutorInfo {
    pub executor_id: String,
    pub phase: String,
    pub executor_type: String,
    pub status: ExecutorStatus,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub version: String,
    pub capabilities: Vec<String>,
}

/// 执行任务
#[cw_serde]
pub struct ExecutionTask {
    pub task_id: String,
    pub token_id: String,
    pub phase: String,
    pub payload: Binary,
    pub priority: u32,
    pub created_at: Timestamp,
    pub deadline: Option<Timestamp>,
    pub retry_count: u32,
    pub max_retries: u32,
}

/// 执行结果
#[cw_serde]
pub struct ExecutionResult {
    pub task_id: String,
    pub executor_id: String,
    pub status: ExecutorStatus,
    pub result_data: Option<Binary>,
    pub error_message: Option<String>,
    pub execution_time: u64, // 执行时间（毫秒）
    pub gas_used: u64,
    pub created_at: Timestamp,
}

/// 执行器执行消息
#[cw_serde]
pub enum ExecutorExecuteMsg {
    /// 执行任务
    ExecuteTask {
        task_id: String,
        token_id: String,
        payload: Binary,
        priority: Option<u32>,
        deadline: Option<Timestamp>,
    },
    /// 暂停执行器
    PauseExecutor {},
    /// 恢复执行器
    ResumeExecutor {},
    /// 更新配置
    UpdateConfig {
        max_retries: Option<u32>,
        timeout: Option<u64>,
        capabilities: Option<Vec<String>>,
    },
    /// 注册到执行器注册表
    RegisterExecutor {
        registry_addr: String,
        phase: String,
        capabilities: Vec<String>,
    },
    /// 取消任务
    CancelTask {
        task_id: String,
        reason: String,
    },
    /// 重试任务
    RetryTask {
        task_id: String,
    },
}

/// 执行器查询消息
#[cw_serde]
#[derive(QueryResponses)]
pub enum ExecutorQueryMsg {
    /// 获取执行器信息
    #[returns(ExecutorInfo)]
    GetExecutorInfo {},
    
    /// 获取任务信息
    #[returns(ExecutionTask)]
    GetTask { task_id: String },
    
    /// 获取执行结果
    #[returns(ExecutionResult)]
    GetExecutionResult { task_id: String },
    
    /// 获取所有任务
    #[returns(Vec<ExecutionTask>)]
    GetAllTasks { 
        start_after: Option<String>, 
        limit: Option<u32> 
    },
    
    /// 获取待执行任务
    #[returns(Vec<ExecutionTask>)]
    GetPendingTasks {},
    
    /// 获取执行统计
    #[returns(ExecutorStats)]
    GetExecutorStats {},
}

/// 执行器统计信息
#[cw_serde]
pub struct ExecutorStats {
    pub total_tasks: u64,
    pub completed_tasks: u64,
    pub failed_tasks: u64,
    pub pending_tasks: u64,
    pub total_execution_time: u64,
    pub average_execution_time: u64,
    pub success_rate: f64,
}

/// 阶段执行器接口
#[cw_serde]
pub enum PhaseExecutorMsg {
    /// 处理问题状态转换
    HandleStateTransition {
        token_id: String,
        from_state: String,
        to_state: String,
        payload: Binary,
    },
    /// 执行阶段特定逻辑
    ExecutePhaseLogic {
        token_id: String,
        phase: String,
        payload: Binary,
    },
    /// 验证阶段完成条件
    ValidatePhaseCompletion {
        token_id: String,
        phase: String,
    },
    /// 回滚阶段操作
    RollbackPhase {
        token_id: String,
        phase: String,
        reason: String,
    },
}

/// 阶段执行器查询消息
#[cw_serde]
#[derive(QueryResponses)]
pub enum PhaseExecutorQueryMsg {
    /// 获取阶段信息
    #[returns(PhaseInfo)]
    GetPhaseInfo { phase: String },
    
    /// 获取阶段状态
    #[returns(PhaseStatus)]
    GetPhaseStatus { token_id: String, phase: String },
    
    /// 获取阶段历史
    #[returns(Vec<PhaseHistory>)]
    GetPhaseHistory { token_id: String },
    
    /// 获取阶段统计
    #[returns(PhaseStats)]
    GetPhaseStats { phase: String },
}

/// 阶段信息
#[cw_serde]
pub struct PhaseInfo {
    pub phase: String,
    pub name: String,
    pub description: String,
    pub order: u32,
    pub required_capabilities: Vec<String>,
    pub estimated_duration: u64, // 预计持续时间（秒）
    pub dependencies: Vec<String>, // 依赖的前置阶段
}

/// 阶段状态
#[cw_serde]
pub struct PhaseStatus {
    pub token_id: String,
    pub phase: String,
    pub status: ExecutorStatus,
    pub started_at: Option<Timestamp>,
    pub completed_at: Option<Timestamp>,
    pub progress: f64, // 进度百分比 (0.0 - 1.0)
    pub error_message: Option<String>,
}

/// 阶段历史
#[cw_serde]
pub struct PhaseHistory {
    pub token_id: String,
    pub phase: String,
    pub action: String,
    pub timestamp: Timestamp,
    pub result: Option<String>,
    pub error: Option<String>,
}

/// 阶段统计
#[cw_serde]
pub struct PhaseStats {
    pub phase: String,
    pub total_executions: u64,
    pub successful_executions: u64,
    pub failed_executions: u64,
    pub average_duration: u64,
    pub success_rate: f64,
}

/// 执行器错误类型
#[cw_serde]
pub enum ExecutorError {
    /// 任务不存在
    TaskNotFound,
    /// 执行器忙碌
    ExecutorBusy,
    /// 任务已存在
    TaskAlreadyExists,
    /// 执行器暂停
    ExecutorPaused,
    /// 任务超时
    TaskTimeout,
    /// 重试次数超限
    MaxRetriesExceeded,
    /// 权限不足
    Unauthorized,
    /// 参数无效
    InvalidParameter,
    /// 阶段不支持
    PhaseNotSupported,
    /// 依赖未满足
    DependencyNotMet,
    /// 未知错误
    Unknown,
}

impl std::fmt::Display for ExecutorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExecutorError::TaskNotFound => write!(f, "Task not found"),
            ExecutorError::ExecutorBusy => write!(f, "Executor is busy"),
            ExecutorError::TaskAlreadyExists => write!(f, "Task already exists"),
            ExecutorError::ExecutorPaused => write!(f, "Executor is paused"),
            ExecutorError::TaskTimeout => write!(f, "Task timeout"),
            ExecutorError::MaxRetriesExceeded => write!(f, "Max retries exceeded"),
            ExecutorError::Unauthorized => write!(f, "Unauthorized"),
            ExecutorError::InvalidParameter => write!(f, "Invalid parameter"),
            ExecutorError::PhaseNotSupported => write!(f, "Phase not supported"),
            ExecutorError::DependencyNotMet => write!(f, "Dependency not met"),
            ExecutorError::Unknown => write!(f, "Unknown error"),
        }
    }
}

impl std::error::Error for ExecutorError {}
