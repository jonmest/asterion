package main

import (
	"benchmarks/shared"
	"errors"
	"fmt"
	"slices"
	"strings"
	"unicode"
)

type point struct{ x, y int }

type maze struct {
	tiles map[point]rune
	start point
}

// Where somebody is, and which keys they have: a bit for each.
type state struct {
	at   point
	keys uint32
}

type direction struct {
	name string
	x, y int
}

var directions = []direction{{"U", 0, -1}, {"R", 1, 0}, {"D", 0, 1}, {"L", -1, 0}}

// How somebody came to a state.
type step struct {
	before    state
	direction string
}

var errNoStart = errors.New("NoStart")
var errNoWay = errors.New("NoWay")

func read(text string) (maze, error) {
	m := maze{tiles: map[point]rune{}}
	hasStart := false
	for y, line := range strings.Split(text, "\n") {
		for x, sign := range line {
			if !strings.ContainsRune("#.SEabcABC", sign) {
				return m, fmt.Errorf("UnknownTile(%q)", sign)
			}
			m.tiles[point{x, y}] = sign
			if sign == 'S' {
				m.start, hasStart = point{x, y}, true
			}
		}
	}
	if !hasStart {
		return m, errNoStart
	}
	return m, nil
}

func bit(key rune) uint32 { return 1 << (unicode.ToLower(key) - 'a') }

// What it is like after a step, unless something is in the way.
func (m maze) after(s state, d direction) (state, bool) {
	s.at = point{s.at.x + d.x, s.at.y + d.y}
	tile, ok := m.tiles[s.at]
	switch {
	case !ok || tile == '#':
		return s, false
	case tile >= 'A' && tile <= 'C':
		return s, s.keys&bit(tile) != 0
	case tile >= 'a' && tile <= 'c':
		s.keys |= bit(tile)
	}
	return s, true
}

// Looks at the places in the order of how far away they are.
func (m maze) shortestWay() (way []string, lookedAt int, err error) {
	start := state{at: m.start}
	steps := map[state]step{}
	seen := map[state]bool{start: true}
	waiting := []state{start}
	for len(waiting) > 0 {
		s := waiting[0]
		waiting = waiting[1:]
		if m.tiles[s.at] == 'E' {
			return wayTo(steps, s), len(seen), nil
		}
		for _, d := range directions {
			if next, ok := m.after(s, d); ok && !seen[next] {
				seen[next] = true
				steps[next] = step{s, d.name}
				waiting = append(waiting, next)
			}
		}
	}
	return nil, 0, errNoWay
}

// The directions from the start to a state, by going back from there.
func wayTo(steps map[state]step, end state) []string {
	var way []string
	for s, ok := steps[end]; ok; s, ok = steps[s.before] {
		way = append(way, s.direction)
	}
	slices.Reverse(way)
	return way
}

// `URRD` for up, two to the right, and down, with a number for more than one: `U2RD`.
func shown(way []string) string {
	var text strings.Builder
	for from := 0; from < len(way); {
		to := from
		for to < len(way) && way[to] == way[from] {
			to++
		}
		if to-from > 1 {
			fmt.Fprint(&text, to-from)
		}
		text.WriteString(way[from])
		from = to
	}
	return text.String()
}

func sign(x, y, size int) byte {
	switch {
	case x == 0 && y == 0:
		return 'S'
	case x == size-1 && y == size-1:
		return 'E'
	case x == size-2 && y == size-1:
		return 'A'
	case x == 0 && y == size-1:
		return 'a'
	case x == size-1 && y == size-2, y%4 == 3 && x != y*7%size && y != size-1:
		return '#'
	case (x*5+y*3)%11 == 0 && y%4 == 1:
		return '#'
	}
	return '.'
}

func main() {
	size := shared.Size()
	var rows []string
	for y := range size {
		row := make([]byte, size)
		for x := range row {
			row[x] = sign(x, y, size)
		}
		rows = append(rows, string(row))
	}
	text := strings.Join(rows, "\n")
	shared.Run(func() string {
		m, err := read(text)
		if err != nil {
			return err.Error()
		}
		way, lookedAt, err := m.shortestWay()
		if err != nil {
			return err.Error()
		}
		text := shown(way)
		return fmt.Sprintf("%d/%d/%s", len(way), lookedAt, text[:min(20, len(text))])
	})
}
