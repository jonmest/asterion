package main

import (
	"benchmarks/shared"
	"fmt"
	"sync"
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

func part(from, size int64) int64 {
	var sum int64
	for start := from; start < from+size; start++ {
		sum += steps(start)
	}
	return sum
}

func main() {
	size := int64(shared.Size())
	shared.Run(func() string {
		var results [64]int64
		var group sync.WaitGroup
		for number := range results {
			group.Add(1)
			go func() {
				defer group.Done()
				results[number] = part(int64(number)*size+1, size)
			}()
		}
		group.Wait()
		var sum int64
		for _, result := range results {
			sum += result
		}
		return fmt.Sprint(sum)
	})
}
