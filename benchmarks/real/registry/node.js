import { numbers, run, size } from "../../shared/rounds.js";

const positions = { neutral: 0, on: 1, off: 2 };

// What happens to an app, and what a source says about an organization.
function eventOf(number) {
  const app = `app ${number % 97}`;
  const at = (number * 7919) % 100003;
  const kind = number % 20;
  if (kind === 0) return { type: "named", app, name: `Name ${number % 1000}`, at };
  if (kind === 1 && number % 97 < 10) return { type: "retired", app };
  const by = { kind: kind < 14 ? "subscription" : "finding", id: number % 5 };
  let position = "on";
  if (number % 7 < 2) position = "neutral";
  else if (number % 7 === 2 && kind >= 14) position = "off";
  return { type: "switched", org: `org ${Math.floor(number / 97) % 1000}`, app, by, position, at };
}

class Registry {
  apps = new Map();
  orgs = new Map();

  app(id) {
    let app = this.apps.get(id);
    if (app === undefined) {
      app = { name: null, given: 0, isRetired: false };
      this.apps.set(id, app);
    }
    return app;
  }

  apply(event) {
    switch (event.type) {
      case "named": {
        const app = this.app(event.app);
        const isLater = event.at > app.given || (event.at === app.given && event.name > app.name);
        if (app.name === null || isLater) {
          app.name = event.name;
          app.given = event.at;
        }
        break;
      }
      case "retired":
        this.app(event.app).isRetired = true;
        break;
      case "switched":
        this.switch(event);
        break;
    }
  }

  // Of two at the same moment, the greater position counts, so in doubt an app is off.
  switch({ org, app, by, position, at }) {
    let switches = this.orgs.get(org);
    if (switches === undefined) {
      switches = new Map();
      this.orgs.set(org, switches);
    }
    // A map of JavaScript takes only texts and numbers by their value, so the key is a text.
    const key = `${app}/${by.kind}/${by.id}`;
    const old = switches.get(key);
    const isLater = old === undefined || at > old.at || (at === old.at && positions[position] > positions[old.position]);
    if (isLater) switches.set(key, { app, position, at });
  }

  activeApps(switches) {
    const on = new Set();
    const off = new Set();
    for (const { app, position } of switches.values()) {
      if (position === "on") on.add(app);
      if (position === "off") off.add(app);
    }
    return [...on]
      .filter((app) => !off.has(app))
      .sort()
      .map((app) => this.apps.get(app))
      .filter((app) => app !== undefined && app.name !== null && !app.isRetired)
      .map((app) => app.name);
  }
}

const events = numbers(size, 1000000000).map(eventOf);
run(() => {
  const registry = new Registry();
  for (const event of events) registry.apply(event);
  let count = 0;
  let length = 0;
  for (const switches of registry.orgs.values()) {
    const names = registry.activeApps(switches);
    count += names.length;
    length += names.join(",").length;
  }
  return `${count}/${length}`;
});
