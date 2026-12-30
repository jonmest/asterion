package main

import (
	"benchmarks/shared"
	"fmt"
	"strings"
)

type kind byte

const (
	same    kind = ' '
	removed kind = '-'
	added   kind = '+'
)

type change struct {
	kind             kind
	line             string
	oldLine, newLine int
}

// Changes that are close to each other, with the first line of each text.
type hunk struct {
	oldLine, newLine int
	changes          []change
}

// For every pair of places, how many lines both texts have in common from there on.
func commonLengths(old, new []string) [][]int32 {
	rows := make([][]int32, len(old)+1)
	rows[len(old)] = make([]int32, len(new)+1)
	for left := len(old) - 1; left >= 0; left-- {
		rows[left] = make([]int32, len(new)+1)
		for right := len(new) - 1; right >= 0; right-- {
			if old[left] == new[right] {
				rows[left][right] = rows[left+1][right+1] + 1
			} else {
				rows[left][right] = max(rows[left+1][right], rows[left][right+1])
			}
		}
	}
	return rows
}

func changesOf(old, new []string) []change {
	lengths := commonLengths(old, new)
	var found []change
	left, right := 0, 0
	add := func(k kind, line string) {
		found = append(found, change{k, line, left + 1, right + 1})
		if k != added {
			left++
		}
		if k != removed {
			right++
		}
	}
	for left < len(old) || right < len(new) {
		switch {
		case right == len(new):
			add(removed, old[left])
		case left == len(old):
			add(added, new[right])
		case old[left] == new[right]:
			add(same, old[left])
		case lengths[left+1][right] >= lengths[left][right+1]:
			add(removed, old[left])
		default:
			add(added, new[right])
		}
	}
	return found
}

// Whether a line is a change, or at most three lines away from one.
func isShown(changes []change, at int) bool {
	for _, near := range changes[max(at-3, 0):min(at+4, len(changes))] {
		if near.kind != same {
			return true
		}
	}
	return false
}

func hunksOf(changes []change) []hunk {
	var hunks []hunk
	isOpen := false
	for at, c := range changes {
		if !isShown(changes, at) {
			isOpen = false
			continue
		}
		if !isOpen {
			hunks = append(hunks, hunk{oldLine: c.oldLine, newLine: c.newLine})
			isOpen = true
		}
		last := &hunks[len(hunks)-1]
		last.changes = append(last.changes, c)
	}
	return hunks
}

func (h hunk) String() string {
	oldCount, newCount := 0, 0
	var lines []string
	for _, c := range h.changes {
		if c.kind != added {
			oldCount++
		}
		if c.kind != removed {
			newCount++
		}
		lines = append(lines, string(c.kind)+c.line)
	}
	head := fmt.Sprintf("@@ -%d,%d +%d,%d @@", h.oldLine, oldCount, h.newLine, newCount)
	return head + "\n" + strings.Join(lines, "\n")
}

func diff(old, new string) string {
	var shown []string
	for _, h := range hunksOf(changesOf(strings.Split(old, "\n"), strings.Split(new, "\n"))) {
		shown = append(shown, h.String())
	}
	return strings.Join(shown, "\n")
}

// The same lines, some of which were changed, removed, or written twice.
func edited(lines []string) []string {
	var result []string
	for at, line := range lines {
		switch at % 37 {
		case 5:
		case 17:
			result = append(result, line+" (changed)")
		case 29:
			result = append(result, line, "a new line after "+line)
		default:
			result = append(result, line)
		}
	}
	return result
}

func main() {
	var lines []string
	for _, number := range shared.Numbers(shared.Size(), 50) {
		lines = append(lines, fmt.Sprintf("line with %d in it", number))
	}
	old, new := strings.Join(lines, "\n"), strings.Join(edited(lines), "\n")
	shared.Run(func() string {
		result := diff(old, new)
		count, last := 0, ""
		for _, line := range strings.Split(result, "\n") {
			if strings.HasPrefix(line, "@@") {
				count, last = count+1, line
			}
		}
		return fmt.Sprintf("%d/%d/%s", count, len(result), strings.ReplaceAll(last, " ", ""))
	})
}
