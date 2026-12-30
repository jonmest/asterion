package main

import (
	"benchmarks/shared"
	"fmt"
	"slices"
)

func turns(order []int) int {
	order = slices.Clone(order)
	turns := 0
	for order[0] != 0 {
		slices.Reverse(order[:order[0]+1])
		turns++
	}
	return turns
}

// Makes the next order, or says that there is none.
func next(order, left []int) bool {
	for place := 1; place < len(order); place++ {
		first := order[0]
		copy(order, order[1:place+1])
		order[place] = first
		if left[place] > 0 {
			left[place]--
			return true
		}
		left[place] = place
	}
	return false
}

func mostTurns(size int) (sum, most int) {
	var order []int
	for number := range size {
		order = append(order, number)
	}
	left := slices.Clone(order)
	sign := 1
	for {
		count := turns(order)
		most = max(most, count)
		sum += sign * count
		sign = -sign
		if !next(order, left) {
			return sum, most
		}
	}
}

func main() {
	size := shared.Size()
	shared.Run(func() string {
		sum, most := mostTurns(size)
		return fmt.Sprintf("%d/%d", sum, most)
	})
}
