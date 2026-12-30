package main

import (
	"benchmarks/shared"
	"fmt"
)

func sum(prices map[string]int64, words []string) int64 {
	var sum int64
	for _, word := range words {
		if price, ok := prices[word]; ok {
			sum += price
		} else {
			sum++
		}
	}
	return sum
}

func main() {
	var words []string
	prices := map[string]int64{}
	for _, number := range shared.Numbers(shared.Size(), 1000000) {
		word := fmt.Sprintf("key %d", number)
		words = append(words, word)
		if number%2 == 0 {
			prices[fmt.Sprintf("key %d", number)] = number
		}
	}
	shared.Run(func() string { return fmt.Sprint(sum(prices, words)) })
}
