use cloudkit_errors::CloudKitError;
use sync_bench_kit::rules::{self, Rule};
use sync_bench_kit::{Error, ErrorCode};

#[derive(Debug, Clone)]
pub struct Explain {
    /// A `CKError.Code` number or name, or a lint or doctor finding's code, as the user pasted it.
    pub error: String,
}

#[derive(Debug)]
pub enum Explanation {
    CloudKitError(&'static CloudKitError),
    Rule(&'static Rule),
}

impl Explanation {
    pub fn to_text(&self) -> String {
        match self {
            Self::CloudKitError(error) => error.to_text(),
            Self::Rule(rule) => rule.to_text(),
        }
    }

    pub fn to_json(&self) -> String {
        match self {
            Self::CloudKitError(error) => error.to_json(),
            Self::Rule(rule) => rule.to_json(),
        }
    }
}

pub fn explain(input: &Explain) -> Result<Explanation, Error> {
    if let Ok(error) = cloudkit_errors::explain(&input.error) {
        return Ok(Explanation::CloudKitError(error));
    }

    rules::find(&input.error)
        .map(Explanation::Rule)
        .ok_or_else(|| Error::new(ErrorCode::ExplainUnknownError, &input.error))
}
