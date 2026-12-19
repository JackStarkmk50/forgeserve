use std::{path::PathBuf, process::Command};

/// A locally installed Ollama model discovered without downloading or starting it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OllamaModel {
    pub name: String,
    pub bytes: u64,
    pub source_path: Option<PathBuf>,
}

/// Errors while asking the local Ollama installation about its models.
#[derive(Debug)]
pub enum OllamaError {
    Unavailable(String),
    InvalidOutput,
}

impl std::fmt::Display for OllamaError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable(detail) => {
                write!(formatter, "could not inspect local Ollama models: {detail}")
            }
            Self::InvalidOutput => {
                write!(formatter, "local Ollama returned an unexpected model list")
            }
        }
    }
}

impl std::error::Error for OllamaError {}

/// Lists models installed in Ollama and resolves their local GGUF blob when Ollama exposes one.
///
/// # Errors
///
/// Returns an error when Ollama is unavailable or its model list cannot be parsed.
pub fn discover_ollama_models() -> Result<Vec<OllamaModel>, OllamaError> {
    let output = Command::new("ollama")
        .arg("list")
        .output()
        .map_err(|error| OllamaError::Unavailable(error.to_string()))?;
    if !output.status.success() {
        return Err(OllamaError::Unavailable(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ));
    }
    let mut models = Vec::new();
    for line in String::from_utf8_lossy(&output.stdout).lines().skip(1) {
        let fields = line.split_whitespace().collect::<Vec<_>>();
        if fields.len() < 4 {
            continue;
        }
        let name = fields[0].to_owned();
        models.push(OllamaModel {
            source_path: ollama_source_path(&name),
            name,
            bytes: parse_size(fields[2], fields[3]).ok_or(OllamaError::InvalidOutput)?,
        });
    }
    Ok(models)
}

fn ollama_source_path(name: &str) -> Option<PathBuf> {
    let output = Command::new("ollama")
        .args(["show", name, "--modelfile"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .find_map(|line| line.strip_prefix("FROM "))
        .map(PathBuf::from)
        .filter(|path| path.is_file())
}

fn parse_size(value: &str, unit: &str) -> Option<u64> {
    let multiplier = match unit {
        "B" => 1,
        "KB" => 1_000,
        "MB" => 1_000_000,
        "GB" => 1_000_000_000,
        "TB" => 1_000_000_000_000,
        _ => return None,
    };
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    let whole = whole.parse::<u64>().ok()?;
    let fractional_digits = u32::try_from(fraction.len()).ok()?;
    let fraction = if fraction.is_empty() {
        0
    } else {
        fraction.parse::<u64>().ok()?
    };
    let divisor = 10_u64.checked_pow(fractional_digits)?;
    whole
        .checked_mul(multiplier)?
        .checked_add(fraction.checked_mul(multiplier)?.checked_div(divisor)?)
}

#[cfg(test)]
mod tests {
    use super::parse_size;

    #[test]
    fn parses_ollama_sizes() {
        assert_eq!(parse_size("3.3", "GB"), Some(3_300_000_000));
        assert_eq!(parse_size("379.4", "MB"), Some(379_400_000));
    }
}
