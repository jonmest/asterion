package main

import (
	"benchmarks/shared"
	"fmt"
	"slices"
)

type kind int

const (
	worker kind = iota
	handler
	device
)

type packet struct{ work, value int64 }

type task struct {
	kind  kind
	inbox []packet
	state int64
}

type system struct {
	tasks         []task
	finished, sum int64
}

// Handles a packet, and says which task gets it next.
func (t *task) handle(p packet, at int) int {
	switch t.kind {
	case worker:
		t.state = (t.state*31 + p.value) % 1000003
		return at + 1
	case handler:
		t.state++
		if p.work%2 == 0 {
			return at + 1
		}
		return at + 2
	default:
		to := at + int(t.state%4) + 1
		t.state += p.value % 5
		return to
	}
}

func (s *system) send(at int, p packet) {
	to := &s.tasks[at%len(s.tasks)]
	to.inbox = append(to.inbox, p)
}

func (s *system) step(at int) {
	t := &s.tasks[at]
	p := t.inbox[0]
	t.inbox = t.inbox[1:]
	to := t.handle(p, at)
	if p.work == 0 {
		s.finished++
		s.sum = (s.sum + t.state) % 1000003
	} else {
		s.send(to, packet{p.work - 1, t.state})
	}
}

func run(packets int64) *system {
	s := &system{}
	for number := range 6 {
		s.tasks = append(s.tasks, task{kind: kind(number % 3), state: int64(number)})
	}
	for number := range packets {
		s.send(int(number%6), packet{50 + number%7, number})
	}
	for {
		at := slices.IndexFunc(s.tasks, func(t task) bool { return len(t.inbox) > 0 })
		if at < 0 {
			return s
		}
		s.step(at)
	}
}

func main() {
	size := int64(shared.Size())
	shared.Run(func() string {
		s := run(size)
		return fmt.Sprintf("%d/%d", s.finished, s.sum)
	})
}
