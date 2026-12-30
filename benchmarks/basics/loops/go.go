package main

import (
	"benchmarks/shared"
	"fmt"
)

func steps(number int64) int64 {
	var steps int64
	for number != 1 {
		if number%2 == 0 {
			number /= 2
		} else {
			number = 3*number + 1
		}
		steps++
	}
	return steps
}

func main() {
	size := int64(shared.Size())
	shared.Run(func() string {
		var sum int64
		for start := int64(1); start <= size; start++ {
			sum += steps(start)
		}
		return fmt.Sprint(sum)
	})
}
