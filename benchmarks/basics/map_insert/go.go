package main

import (
	"benchmarks/shared"
	"fmt"
)

func counted(words []string) map[string]int64 {
	counts := map[string]int64{}
	for _, word := range words {
		counts[word]++
	}
	return counts
}

func main() {
	size := shared.Size()
	var words []string
	for _, number := range shared.Numbers(size, int64(size)*2) {
		words = append(words, fmt.Sprintf("key %d", number))
	}
	shared.Run(func() string { return fmt.Sprint(len(counted(words))) })
}
