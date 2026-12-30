package main

import (
	"benchmarks/shared"
	"fmt"
)

// Says with `false` that the product ended early, with `otherwise`.
func product(numbers []int64, otherwise int64) (int64, bool) {
	if len(numbers) == 0 {
		return 1, true
	}
	if numbers[0] == 0 {
		return otherwise, false
	}
	rest, ok := product(numbers[1:], otherwise)
	if !ok {
		return rest, false
	}
	return numbers[0] * rest % 1000003, true
}

func main() {
	size := int64(shared.Size())
	var numbers []int64
	for number := int64(1000); number >= 0; number-- {
		numbers = append(numbers, number)
	}
	shared.Run(func() string {
		var last int64
		for round := range size {
			result, _ := product(numbers, last)
			last = (result*31 + round) % 1009
		}
		return fmt.Sprint(last)
	})
}
