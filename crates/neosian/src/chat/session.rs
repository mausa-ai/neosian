//! What a session is called when it listens: the same ID the session's
//! context banner gives the agent, and its directory's name.

use std::path::Path;

/// The ID neosian gives the native session `native` of `agent`, as its
/// hooks do: under the directory's profile, or the native ID itself.
pub fn id(agent: &str, native: &str, directory: &Path) -> String {
    match crate::profile::resolve::selected(None, directory) {
        Ok(Some(found)) => crate::record::profile::conversation_id(
            &found.profile.conversation_prefix(),
            &found.installation_id,
            agent,
            native,
        ),
        _ => native.into(),
    }
}

/// The checkout's directory name as the host takes a project: lowercase
/// letters, digits, `-` and `_`.
pub fn project(directory: &Path) -> Option<String> {
    let checkout = directory.ancestors().find(|at| at.join(".git").exists());
    let name = checkout.unwrap_or(directory).file_name()?.to_string_lossy();
    let mut slug = String::new();
    for ch in name.to_lowercase().chars() {
        match ch {
            'a'..='z' | '0'..='9' | '_' => slug.push(ch),
            _ if !slug.is_empty() && !slug.ends_with('-') => slug.push('-'),
            _ => {}
        }
    }
    let slug: String = slug.trim_start_matches('_').chars().take(64).collect();
    let slug = slug.trim_end_matches('-').to_owned();
    (!slug.is_empty()).then_some(slug)
}

#[cfg(test)]
mod tests {
    use super::project;
    use std::path::Path;

    #[test]
    fn a_project_is_its_directorys_name_as_the_host_takes_it() {
        let named = |path: &str| project(Path::new(path));
        assert_eq!(named("/x/My App (2)").as_deref(), Some("my-app-2"));
        assert_eq!(
            named("/x/cloud.neosian.com").as_deref(),
            Some("cloud-neosian-com")
        );
        assert_eq!(named("/x/__y").as_deref(), Some("y"));
        assert_eq!(named("/x/日本"), None);
        assert_eq!(named("/"), None);
    }
}
