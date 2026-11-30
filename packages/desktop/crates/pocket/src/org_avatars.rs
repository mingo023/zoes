use crate::desktop::Desktop;
use git::github;
use gpui_kit::*;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The GitHub owner pictures saved so far, by project; a project with no icon of its own shows its owner's.
#[derive(Default)]
pub(crate) struct OrgAvatars {
    asked: HashSet<String>,
    saved: HashMap<String, PathBuf>,
}

impl OrgAvatars {
    pub(crate) fn path(&self, project: &str) -> Option<&Path> {
        self.saved.get(project).map(PathBuf::as_path)
    }

    /// Those of `projects` not seen before, now marked seen, so each is looked up once a run.
    fn ask<'a>(&mut self, projects: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        projects.into_iter().filter(|p| self.asked.insert(p.to_string())).map(str::to_string).collect()
    }
}

impl Desktop {
    /// Fetches each new project's owner picture. A project `readable` rejects, on a host not connected, isn't marked seen, so a later call retries it.
    pub(crate) fn fetch_org_avatars(&mut self, readable: fn(&str) -> bool, cx: &mut Context<Self>) {
        let wanted = self.prs.org_avatars.ask(self.store.projects.iter().map(String::as_str).filter(|&p| readable(p)));
        if wanted.is_empty() {
            return;
        }
        let dir = self.store.home().join("org-avatars");
        let task = cx.background_executor().spawn(async move { owner_pictures(wanted, &dir) });
        cx.spawn(async move |this, cx| {
            let saved = task.await;
            if saved.is_empty() {
                return;
            }
            this.update(cx, |d, cx| {
                d.prs.org_avatars.saved.extend(saved);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

/// Each of `projects` on github.com with its owner's picture, downloaded once per owner so projects of one org don't write the same file at once.
fn owner_pictures(projects: Vec<String>, dir: &Path) -> Vec<(String, PathBuf)> {
    let mut by_owner: HashMap<String, Option<PathBuf>> = HashMap::new();
    projects
        .into_iter()
        .filter_map(|project| {
            let remote = git::origin_url(&hosts::runner_for(&project), &project)?;
            let (owner, url) = github::owner_avatar(&remote)?;
            let path = by_owner.entry(owner).or_insert_with_key(|owner| {
                let path = dir.join(format!("{owner}.png"));
                (std::fs::create_dir_all(dir).is_ok() && github::fetch_avatar(&url, &path)).then_some(path)
            });
            Some((project, path.clone()?))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::OrgAvatars;

    #[test]
    fn each_project_is_asked_for_once() {
        let mut avatars = OrgAvatars::default();
        assert_eq!(avatars.ask(["/code/app", "/code/api"]), ["/code/app", "/code/api"]);
        assert_eq!(avatars.ask(["/code/api", "/code/web"]), ["/code/web"]);
    }
}
