package main

import (
	"benchmarks/shared"
	"fmt"
	"sync"
)

func sum(count int) int {
	results := make([]int, count)
	var group sync.WaitGroup
	for number := range count {
		group.Add(1)
		go func() {
			defer group.Done()
			results[number] = number * number % 1000
		}()
	}
	group.Wait()
	sum := 0
	for _, result := range results {
		sum += result
	}
	return sum
}

func main() {
	size := shared.Size()
	shared.Run(func() string { return fmt.Sprint(sum(size)) })
}
