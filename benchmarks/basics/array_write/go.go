package main

import (
	"benchmarks/shared"
	"fmt"
	"slices"
)

func mixed(numbers, places []int64) int64 {
	mixed := slices.Clone(numbers)
	counts := make([]int64, 1000)
	for at, number := range mixed {
		other := int(places[at]) % (at + 1)
		mixed[at], mixed[other] = mixed[other], number
		counts[number%1000]++
	}
	return mixed[0] + mixed[len(mixed)/2]*7 + counts[42]*11
}

func main() {
	numbers := shared.Numbers(shared.Size(), 1000000)
	places := slices.Clone(numbers)
	slices.Reverse(places)
	shared.Run(func() string { return fmt.Sprint(mixed(numbers, places)) })
}
