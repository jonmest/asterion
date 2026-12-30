package main

import (
	"benchmarks/shared"
	"fmt"
)

type order struct {
	total  int64
	isPaid bool
}

// Go has no chains in its library, so people write the loop.
func income(orders []order) int64 {
	var sum int64
	for _, o := range orders {
		if o.isPaid {
			sum += o.total * 2
		}
	}
	return sum
}

func main() {
	var orders []order
	for _, number := range shared.Numbers(shared.Size(), 1000) {
		orders = append(orders, order{number, number%3 != 0})
	}
	shared.Run(func() string { return fmt.Sprint(income(orders)) })
}
