use crate::git_ui::gh_accounts::Gh;
use crate::util::run_login;
use git::github::{self, GhStatus};
use git::triage::{Found, SEARCHES, read, search_argv};

/// A machine `gh` runs on, and a folder there to run it in.
#[derive(Clone, Debug)]
pub(crate) struct Machine {
    pub(crate) name: String,
    pub(crate) dir: String,
    /// This Mac, whose `gh` missing is worth saying; a host may well do without.
    pub(crate) here: bool,
}

/// This Mac, then each host once, at the first of `projects` on it.
pub(super) fn machines(here: &str, projects: Vec<String>, name: impl Fn(&str) -> String) -> Vec<Machine> {
    let mut all = vec![Machine { name: here.into(), dir: "/".into(), here: true }];
    for dir in projects {
        let Some(host) = hosts::split(&dir).0 else { continue };
        if all.iter().all(|m| hosts::split(&m.dir).0 != Some(host)) {
            all.push(Machine { name: name(host), dir, here: false });
        }
    }
    all
}

/// An account and where to act as it: on the first machine signed in to it.
#[derive(Clone)]
pub(super) struct Account {
    pub(super) login: String,
    pub(super) gh: Gh,
    pub(super) dir: String,
    pub(super) machines: Vec<String>,
}

/// A machine with no account to read, and why.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Absent {
    pub(super) machine: String,
    pub(super) installed: bool,
}

pub(super) struct Loaded {
    pub(super) accounts: Vec<Account>,
    pub(super) absent: Vec<Absent>,
    pub(super) found: Vec<(String, Result<Found, String>)>,
}

/// Each login once with every machine it's on, in the order the machines list them, and the machines with none.
fn accounts(machines: &[(Machine, GhStatus)], gh: &Gh) -> (Vec<Account>, Vec<Absent>) {
    let (mut all, mut absent): (Vec<Account>, Vec<Absent>) = Default::default();
    for (machine, status) in machines {
        let logins = match status {
            GhStatus::Ready { accounts, .. } => accounts.as_slice(),
            GhStatus::Missing if !machine.here => continue,
            GhStatus::Missing | GhStatus::SignedOut { .. } => {
                absent.push(Absent { machine: machine.name.clone(), installed: *status != GhStatus::Missing });
                continue;
            }
        };
        for login in logins {
            match all.iter_mut().find(|a| a.login == *login) {
                Some(known) => known.machines.push(machine.name.clone()),
                None => all.push(Account { login: login.clone(), gh: gh.acting(login), dir: machine.dir.clone(), machines: vec![machine.name.clone()] }),
            }
        }
    }
    (all, absent)
}

fn search(account: &Account) -> Result<Found, String> {
    let answers: Vec<Result<String, String>> = std::thread::scope(|s| {
        let runs = SEARCHES.map(|q| s.spawn(move || account.gh.run(&search_argv(q), &account.dir, "")));
        runs.into_iter().map(|r| r.join().unwrap_or_else(|_| Err("The search stopped.".into()))).collect()
    });
    let [involved, asked, closed] = answers.try_into().expect("one answer per search");
    read(&account.login, [&involved?, &asked?, &closed?]).ok_or_else(|| "GitHub's answer couldn't be read.".to_string())
}

/// Asks every machine who is signed in, then GitHub what each of them has. Blocks on `gh`, so only off the UI thread.
pub(super) fn load(machines: Vec<Machine>, gh: &Gh) -> Loaded {
    let signed: Vec<(Machine, GhStatus)> = std::thread::scope(|s| {
        let runs: Vec<_> = machines
            .into_iter()
            .map(|m| {
                s.spawn(move || {
                    let status = github::status(run_login(github::VERSION, &m.dir, ""), run_login(github::AUTH, &m.dir, ""));
                    (m, status)
                })
            })
            .collect();
        runs.into_iter().filter_map(|r| r.join().ok()).collect()
    });
    let (accounts, absent) = accounts(&signed, gh);
    let found = std::thread::scope(|s| {
        let runs: Vec<_> = accounts.iter().map(|a| (a.login.clone(), s.spawn(move || search(a)))).collect();
        runs.into_iter().map(|(login, r)| (login, r.join().unwrap_or_else(|_| Err("The search stopped.".into())))).collect()
    });
    Loaded { accounts, absent, found }
}

#[cfg(test)]
mod tests {
    use super::{Absent, Machine, accounts, machines};
    use crate::git_ui::gh_accounts::GhAccounts;
    use git::github::GhStatus;

    fn machine(name: &str, dir: &str) -> Machine {
        Machine { name: name.into(), dir: dir.into(), here: dir == "/" }
    }

    fn ready(logins: &[&str]) -> GhStatus {
        GhStatus::Ready { version: "2.95.0".into(), login: logins[0].into(), accounts: logins.iter().map(|l| l.to_string()).collect() }
    }

    #[test]
    fn each_host_is_asked_once_from_its_first_project() {
        let projects = ["/code/app", "//vps/a", "//vps/b", "//box/c"].map(String::from).to_vec();
        let got: Vec<_> = machines("This Mac", projects, str::to_uppercase).into_iter().map(|m| (m.name, m.dir, m.here)).collect();
        assert_eq!(got, [("This Mac", "/", true), ("VPS", "//vps/a", false), ("BOX", "//box/c", false)].map(|(n, d, h)| (n.to_string(), d.to_string(), h)));
    }

    #[test]
    fn an_account_on_two_machines_shows_once_and_acts_from_the_first() {
        let gh = GhAccounts::default().gh(None);
        let machines = [(machine("This Mac", "/"), ready(&["me", "work"])), (machine("vps", "//vps/app"), ready(&["work", "bot"]))];
        let (all, absent) = accounts(&machines, &gh);
        let got: Vec<_> = all.iter().map(|a| (a.login.as_str(), a.dir.as_str(), a.machines.join(","))).collect();
        assert_eq!(got, [("me", "/", "This Mac".into()), ("work", "/", "This Mac,vps".into()), ("bot", "//vps/app", "vps".to_string())]);
        assert!(absent.is_empty());
        assert_eq!(all[1].gh.account(), Some("work"));
    }

    #[test]
    fn a_machine_signed_out_is_named_and_a_host_without_gh_isnt() {
        let gh = GhAccounts::default().gh(None);
        let out = GhStatus::SignedOut { version: "2.95.0".into() };
        let machines = [(machine("This Mac", "/"), GhStatus::Missing), (machine("vps", "//vps/a"), out), (machine("box", "//box/a"), GhStatus::Missing)];
        let absent = |m: &str, installed| Absent { machine: m.into(), installed };
        assert_eq!(accounts(&machines, &gh).1, [absent("This Mac", false), absent("vps", true)]);
    }
}
