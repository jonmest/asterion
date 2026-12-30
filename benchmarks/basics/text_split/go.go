package main

import (
	"benchmarks/shared"
	"fmt"
	"strconv"
	"strings"
)

func total(text string) int64 {
	var total int64
	for _, line := range strings.Split(text, "\n") {
		fields := strings.Split(line, ";")
		if len(fields) != 3 {
			continue
		}
		count, err := strconv.ParseInt(fields[1], 10, 64)
		if err != nil {
			continue
		}
		price, err := strconv.ParseInt(strings.TrimSpace(fields[2]), 10, 64)
		if err != nil {
			continue
		}
		total += count * price
	}
	return total
}

func main() {
	var lines []string
	for _, number := range shared.Numbers(shared.Size(), 100000) {
		if number%50 == 0 {
			lines = append(lines, "# a remark")
		} else {
			lines = append(lines, fmt.Sprintf("item %d;%d; %d ", number, number%9, number%1000))
		}
	}
	text := strings.Join(lines, "\n")
	shared.Run(func() string { return fmt.Sprint(total(text)) })
}
