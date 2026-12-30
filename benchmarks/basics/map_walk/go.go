package main

import (
	"benchmarks/shared"
	"fmt"
)

func main() {
	prices := map[int64]int64{}
	for _, number := range shared.Numbers(shared.Size(), 1000000000) {
		prices[number] = number % 100
	}
	shared.Run(func() string {
		var sum int64
		for item, price := range prices {
			if item%3 == 0 {
				sum += price
			}
		}
		return fmt.Sprint(sum)
	})
}
