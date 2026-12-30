package main

import (
	"benchmarks/shared"
	"cmp"
	"fmt"
	"maps"
	"slices"
	"strconv"
	"strings"
)

type entry struct {
	path         string
	status       uint16
	milliseconds int64
}

func readLine(line string) (entry, bool) {
	fields := strings.Split(line, " ")
	if len(fields) != 5 {
		return entry{}, false
	}
	status, err := strconv.ParseUint(fields[3], 10, 16)
	if err != nil {
		return entry{}, false
	}
	text, ok := strings.CutSuffix(fields[4], "ms")
	if !ok {
		return entry{}, false
	}
	milliseconds, err := strconv.ParseInt(text, 10, 64)
	if err != nil {
		return entry{}, false
	}
	path, _, _ := strings.Cut(fields[2], "?")
	return entry{path, uint16(status), milliseconds}, true
}

// The time that so many of a hundred requests did not take longer than. The times are sorted.
func percentile(times []int64, percent int) int64 {
	at := max(len(times)*percent, 1) / 100
	if at >= len(times) {
		return 0
	}
	return times[at]
}

func report(log string) []string {
	paths, statuses := map[string]int{}, map[uint16]int{}
	var times []int64
	for _, line := range strings.Split(log, "\n") {
		if e, ok := readLine(line); ok {
			paths[e.path]++
			statuses[e.status]++
			times = append(times, e.milliseconds)
		}
	}
	busiest := slices.SortedFunc(maps.Keys(paths), func(one, other string) int {
		return cmp.Or(cmp.Compare(paths[other], paths[one]), strings.Compare(one, other))
	})
	slices.Sort(times)

	var found []string
	for _, path := range busiest[:min(3, len(busiest))] {
		found = append(found, fmt.Sprintf("%s=%d", path, paths[path]))
	}
	for _, status := range slices.Sorted(maps.Keys(statuses)) {
		found = append(found, fmt.Sprintf("%d=%d", status, statuses[status]))
	}
	return append(found, fmt.Sprintf("p50=%d", percentile(times, 50)), fmt.Sprintf("p99=%d", percentile(times, 99)))
}

func line(number int64) string {
	if number%50 == 0 {
		return "the server was started again"
	}
	method, query, status := "GET", "", 200+number%2*104
	if number%3 == 0 {
		method = "POST"
	}
	if number%4 == 0 {
		query = fmt.Sprintf("?page=%d", number%9)
	}
	if number%37 == 0 {
		status = 500
	}
	path := number % 1000 * (number % 1000) / 5000
	return fmt.Sprintf("2026-12-01T10:00:00Z %s /books/%d%s %d %dms", method, path, query, status, number%300)
}

func main() {
	var lines []string
	for _, number := range shared.Numbers(shared.Size(), 1000000) {
		lines = append(lines, line(number))
	}
	log := strings.Join(lines, "\n")
	shared.Run(func() string { return strings.Join(report(log), ",") })
}
