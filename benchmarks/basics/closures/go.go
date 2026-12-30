package main

import (
	"benchmarks/shared"
	"fmt"
)

type step func(int64) int64

func plus(amount int64) step {
	return func(number int64) int64 { return number + amount }
}

func times(factor int64) step {
	return func(number int64) int64 { return number * factor }
}

func twice(change step, number int64) int64 {
	return change(change(number))
}

func changed(steps []step, size int64) int64 {
	number := int64(1)
	for round := range size {
		for _, step := range steps {
			number = step(number)
		}
		number = twice(func(old int64) int64 { return (old + round) % 1000003 }, number)
	}
	return number
}

func main() {
	size := int64(shared.Size())
	steps := []step{plus(3), times(7), plus(-1), times(2)}
	shared.Run(func() string { return fmt.Sprint(changed(steps, size)) })
}
