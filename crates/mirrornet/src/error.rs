use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("rpc error: {0}")]
    Rpc(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("xdr error: {0}")]
    Xdr(String),
    #[error("invalid argument: {0}")]
    InvalidArg(String),
    #[error("contract execution failed: {0}")]
    Host(String),
    #[error("fork setup failed: {0}")]
    Fork(String),
}

impl From<soroban_sdk::xdr::Error> for Error {
    fn from(e: soroban_sdk::xdr::Error) -> Self {
        Error::Xdr(e.to_string())
    }
}
