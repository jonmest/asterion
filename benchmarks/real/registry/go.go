package main

import (
	"benchmarks/shared"
	"fmt"
	"slices"
	"strings"
)

// What happens to an app, and what a source says about an organization.
type event interface{ applyTo(r *registry) }

type named struct {
	app, name string
	at        int64
}

type retired struct{ app string }

type switched struct {
	org, app string
	by       source
	position position
	at       int64
}

type source struct {
	kind kind
	id   int64
}

type kind int

const (
	subscription kind = iota
	finding
)

// Of two at the same moment, the greater one counts, so in doubt an app is off.
type position int

const (
	neutral position = iota
	on
	off
)

type app struct {
	name      string
	given     int64
	isNamed   bool
	isRetired bool
}

type switchKey struct {
	app string
	by  source
}

type switchState struct {
	moved    int64
	position position
}

type registry struct {
	apps map[string]*app
	orgs map[string]map[switchKey]switchState
}

func eventOf(number int64) event {
	app := fmt.Sprintf("app %d", number%97)
	at := number * 7919 % 100003
	k := number % 20
	switch {
	case k == 0:
		return named{app, fmt.Sprintf("Name %d", number%1000), at}
	case k == 1 && number%97 < 10:
		return retired{app}
	}
	by := source{subscription, number % 5}
	if k >= 14 {
		by.kind = finding
	}
	to := on
	switch number % 7 {
	case 0, 1:
		to = neutral
	case 2:
		if by.kind == finding {
			to = off
		}
	}
	return switched{fmt.Sprintf("org %d", number/97%1000), app, by, to, at}
}

func (r *registry) app(id string) *app {
	known, ok := r.apps[id]
	if !ok {
		known = &app{}
		r.apps[id] = known
	}
	return known
}

func (e named) applyTo(r *registry) {
	known := r.app(e.app)
	if !known.isNamed || e.at > known.given || e.at == known.given && e.name > known.name {
		known.name, known.given, known.isNamed = e.name, e.at, true
	}
}

func (e retired) applyTo(r *registry) { r.app(e.app).isRetired = true }

func (e switched) applyTo(r *registry) {
	switches, ok := r.orgs[e.org]
	if !ok {
		switches = map[switchKey]switchState{}
		r.orgs[e.org] = switches
	}
	key := switchKey{e.app, e.by}
	old, ok := switches[key]
	if !ok || e.at > old.moved || e.at == old.moved && e.position > old.position {
		switches[key] = switchState{e.at, e.position}
	}
}

func (r *registry) activeApps(switches map[switchKey]switchState) []string {
	isOn, isOff := map[string]bool{}, map[string]bool{}
	for key, state := range switches {
		switch state.position {
		case on:
			isOn[key.app] = true
		case off:
			isOff[key.app] = true
		}
	}
	var ids []string
	for id := range isOn {
		if !isOff[id] {
			ids = append(ids, id)
		}
	}
	slices.Sort(ids)
	var names []string
	for _, id := range ids {
		if known, ok := r.apps[id]; ok && known.isNamed && !known.isRetired {
			names = append(names, known.name)
		}
	}
	return names
}

func main() {
	var events []event
	for _, number := range shared.Numbers(shared.Size(), 1000000000) {
		events = append(events, eventOf(number))
	}
	shared.Run(func() string {
		r := &registry{map[string]*app{}, map[string]map[switchKey]switchState{}}
		for _, e := range events {
			e.applyTo(r)
		}
		count, length := 0, 0
		for _, switches := range r.orgs {
			names := r.activeApps(switches)
			count += len(names)
			length += len(strings.Join(names, ","))
		}
		return fmt.Sprintf("%d/%d", count, length)
	})
}
