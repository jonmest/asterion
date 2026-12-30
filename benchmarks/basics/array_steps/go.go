package main

import (
	"benchmarks/shared"
	"fmt"
)

func work(numbers []int64) int64 {
	tripled := make([]int64, len(numbers))
	for i, number := range numbers {
		tripled[i] = number * 3
	}
	var even []int64
	for _, number := range tripled {
		if number%2 == 0 {
			even = append(even, number)
		}
	}
	var sum int64
	for _, number := range even {
		sum += number
	}
	return sum + int64(len(tripled)) + int64(len(even))
}

func main() {
	numbers := shared.Numbers(shared.Size(), 1000)
	shared.Run(func() string { return fmt.Sprint(work(numbers)) })
}
