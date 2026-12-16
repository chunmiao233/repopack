#[derive(Debug)]
pub enum Error {
    Usage(String),
    Runtime(String),
    Budget { budget: u64, required: u64 },
    Internal(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn usage(reason: impl Into<String>) -> Self {
        Self::Usage(reason.into())
    }

    pub fn runtime(reason: impl Into<String>) -> Self {
        Self::Runtime(reason.into())
    }

    pub fn budget(budget: u64, required: u64) -> Self {
        Self::Budget { budget, required }
    }

    pub fn internal(reason: impl Into<String>) -> Self {
        let reason: String = reason.into();
        Self::Internal(format!("internal consistency failure: {reason}"))
    }

    pub fn tokenizer(reason: impl Into<String>) -> Self {
        let reason: String = reason.into();
        Self::Internal(format!("tokenizer failure: {reason}"))
    }

    pub fn exit_code(&self) -> i32 {
        match self {
            Self::Usage(_) => 2,
            Self::Runtime(_) => 3,
            Self::Budget { .. } => 4,
            Self::Internal(_) => 5,
        }
    }

    pub fn diagnostic(&self) -> String {
        match self {
            Self::Budget { budget, required } => format!("budget={budget} required={required}"),
            Self::Usage(reason) | Self::Runtime(reason) | Self::Internal(reason) => {
                format!("repopack: {reason}")
            }
        }
    }

    pub fn emit_stderr(&self) {
        eprintln!("{}", self.diagnostic());
    }
}
