package main

import (
	"benchmarks/shared"
	"fmt"
)

func primes(limit int) int {
	crossed := make([]bool, limit)
	found := 0
	for number := 2; number < limit; number++ {
		if crossed[number] {
			continue
		}
		found++
		for multiple := number * number; multiple < limit; multiple += number {
			crossed[multiple] = true
		}
	}
	return found
}

func main() {
	size := shared.Size()
	shared.Run(func() string { return fmt.Sprint(primes(size)) })
}
