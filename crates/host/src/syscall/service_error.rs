use super::{i2c::I2cServiceError, spi::SpiServiceError};
use nineto5_lang::HostError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum HostServiceError {
    #[error("I²C service failed: {0:?}")]
    I2c(I2cServiceError),
    #[error("SPI service failed: {0:?}")]
    Spi(SpiServiceError),
}

impl From<I2cServiceError> for HostServiceError {
    fn from(error: I2cServiceError) -> Self {
        Self::I2c(error)
    }
}

impl From<SpiServiceError> for HostServiceError {
    fn from(error: SpiServiceError) -> Self {
        Self::Spi(error)
    }
}

impl HostError for HostServiceError {}
