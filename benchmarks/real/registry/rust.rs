use std::collections::{BTreeSet, HashMap};

/// What happens to an app, and what a source says about an organization.
enum Event {
    Named {
        app: String,
        name: String,
        at: i64,
    },
    Retired {
        app: String,
    },
    Switched {
        org: String,
        app: String,
        by: Source,
        position: Position,
        at: i64,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Source {
    kind: Kind,
    id: i64,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Subscription,
    Finding,
}

/// Of two at the same moment, the greater one counts, so in doubt an app is off.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Position {
    Neutral,
    On,
    Off,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Switch {
    moved: i64,
    position: Position,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Name {
    given: i64,
    name: String,
}

#[derive(Default)]
struct App {
    name: Option<Name>,
    is_retired: bool,
}

#[derive(Default)]
struct Registry {
    apps: HashMap<String, App>,
    orgs: HashMap<String, HashMap<(String, Source), Switch>>,
}

fn event(number: i64) -> Event {
    let app = format!("app {}", number % 97);
    let at = number * 7919 % 100003;
    let kind = number % 20;
    match kind {
        0 => Event::Named {
            app,
            name: format!("Name {}", number % 1000),
            at,
        },
        1 if number % 97 < 10 => Event::Retired { app },
        _ => {
            let kind = if kind < 14 {
                Kind::Subscription
            } else {
                Kind::Finding
            };
            let position = match number % 7 {
                0 | 1 => Position::Neutral,
                2 if kind == Kind::Finding => Position::Off,
                _ => Position::On,
            };
            let org = format!("org {}", number / 97 % 1000);
            Event::Switched {
                org,
                app,
                by: Source {
                    kind,
                    id: number % 5,
                },
                position,
                at,
            }
        }
    }
}

impl Registry {
    fn apply(&mut self, event: Event) {
        match event {
            Event::Named { app, name, at } => {
                let app = self.apps.entry(app).or_default();
                let new = Some(Name { given: at, name });
                if new > app.name {
                    app.name = new;
                }
            }
            Event::Retired { app } => self.apps.entry(app).or_default().is_retired = true,
            Event::Switched {
                org,
                app,
                by,
                position,
                at,
            } => {
                let new = Switch {
                    moved: at,
                    position,
                };
                let switches = self.orgs.entry(org).or_default();
                let switch = switches.entry((app, by)).or_insert(new);
                *switch = new.max(*switch);
            }
        }
    }

    fn name_in_use(&self, app: &str) -> Option<&str> {
        let app = self.apps.get(app).filter(|app| !app.is_retired)?;
        app.name.as_ref().map(|name| name.name.as_str())
    }

    fn active_apps(&self, switches: &HashMap<(String, Source), Switch>) -> Vec<&str> {
        let of = |position| -> BTreeSet<&str> {
            let there = switches
                .iter()
                .filter(|(_, switch)| switch.position == position);
            there.map(|((app, _), _)| app.as_str()).collect()
        };
        let (on, off) = (of(Position::On), of(Position::Off));
        on.difference(&off)
            .filter_map(|app| self.name_in_use(app))
            .collect()
    }
}

fn main() {
    let numbers = rounds::numbers(rounds::size(), 1_000_000_000);
    rounds::run_with(
        || numbers.iter().copied().map(event).collect::<Vec<Event>>(),
        |events| {
            let mut registry = Registry::default();
            for event in events {
                registry.apply(event);
            }
            let active: Vec<_> = registry
                .orgs
                .values()
                .map(|org| registry.active_apps(org))
                .collect();
            let count: usize = active.iter().map(Vec::len).sum();
            let names: usize = active.iter().map(|names| names.join(",").len()).sum();
            format!("{count}/{names}")
        },
    );
}
