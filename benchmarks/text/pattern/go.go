package main

import (
	"benchmarks/shared"
	"fmt"
	"regexp"
	"strconv"
	"strings"
)

var request = regexp.MustCompile(`(GET|POST) (/[a-z]+)/\d+ (\d{3}) (\d+)ms`)

func slowTime(log string) (count, time int64) {
	for _, found := range request.FindAllStringSubmatch(log, -1) {
		if found[3] == "500" {
			count++
		}
		if milliseconds, err := strconv.ParseInt(found[4], 10, 64); err == nil {
			time += milliseconds
		}
	}
	return count, time
}

func line(number int64) string {
	method, status := "GET", 200
	if number%3 == 0 {
		method = "POST"
	}
	if number%11 == 0 {
		status = 500
	}
	return fmt.Sprintf("2026-12-01T10:00:00Z info %s /books/%d %d %dms from 10.0.0.%d",
		method, number, status, number%300, number%250)
}

func main() {
	var lines []string
	for _, number := range shared.Numbers(shared.Size(), 100000) {
		lines = append(lines, line(number))
	}
	log := strings.Join(lines, "\n")
	shared.Run(func() string {
		count, time := slowTime(log)
		return fmt.Sprintf("%d/%d", count, time)
	})
}
