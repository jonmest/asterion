package main

import (
	"benchmarks/shared"
	"fmt"
	"strings"
)

func matching(names []string, wanted string) int64 {
	var sum int64
	for _, name := range names {
		if name == wanted {
			sum++
		}
		if name < wanted {
			sum += 2
		}
		if strings.HasPrefix(name, "image 1") {
			sum += 3
		}
		if strings.HasSuffix(name, ".png") {
			sum += 4
		}
		if strings.Contains(name, "77") {
			sum += 5
		}
	}
	return sum
}

func main() {
	var names []string
	for _, number := range shared.Numbers(shared.Size(), 10000) {
		kind := "jpeg"
		if number%3 == 0 {
			kind = "png"
		}
		names = append(names, fmt.Sprintf("image %d.%s", number, kind))
	}
	shared.Run(func() string { return fmt.Sprint(matching(names, "image 4242.png")) })
}
