//! Update decisions are pure over a release and an installation's receipt.

use super::{receipt, version::Version};
use crate::{clients::context::Context, shape};

/// For an installation that neosian cannot replace itself.
const INSTALL: &str = "curl -fsS https://neosian.com/install | sh";

pub struct Decision {
    pub action: &'static str,
    pub line: String,
    pub current: String,
    pub latest: Option<Version>,
}

pub fn plan(
    current: &str,
    latest: Option<&Version>,
    context: &Context,
    applying: bool,
    major: bool,
) -> Decision {
    let Some(latest) = latest else {
        return Decision {
            action: "unreachable",
            line: "GitHub Releases is unreachable; nothing checked".into(),
            current: current.into(),
            latest: None,
        };
    };
    let mut decision = Decision {
        action: "current",
        line: format!("neosian {current} is current"),
        current: current.into(),
        latest: Some(latest.clone()),
    };
    let installed = Version::parse(current);
    if installed.as_ref().is_some_and(|v| latest <= v) {
        return decision;
    }
    let owned = receipt::owned(context, current);
    let kind = shape::kind(&context.env);
    let jump = installed.as_ref().is_some_and(|v| v.major != latest.major);
    let mut command = shape::upgrade(kind, &latest.to_string());
    if jump && kind != "container" {
        command.push_str(" --major");
    }
    decision.action = "notify";
    decision.line = format!("neosian {latest} is available (you have {current}): {command}");
    if !applying {
        return decision;
    }
    let refusal = if let Err(why) = &owned {
        // Its own command would say the same, so it is not the one to name.
        if kind != "container" {
            command = INSTALL.into();
        }
        Some((*why).to_owned())
    } else if installed.is_none() {
        Some("the installed version is not recognised".into())
    } else if jump && !major {
        Some(format!("{latest} is a new major"))
    } else if !latest.final_release && installed.as_ref().is_some_and(|v| v.final_release) {
        Some(format!("{latest} is a pre-release and {current} is not"))
    } else {
        None
    };
    if let Some(why) = refusal {
        decision.action = "refuse";
        decision.line = format!("not applied ({why}); run it yourself: {command}");
    } else {
        decision.action = "apply";
        decision.line = format!("Installing neosian {latest} (you have {current})");
    }
    decision
}
