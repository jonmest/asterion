package main

import (
	"benchmarks/shared"
	"fmt"
	"slices"
)

func main() {
	numbers := shared.Numbers(shared.Size(), 1000000)
	shared.Run(func() string {
		sorted := slices.Clone(numbers)
		slices.Sort(sorted)
		return fmt.Sprintf("%d/%d/%d", sorted[0], sorted[len(sorted)/2], sorted[len(sorted)-1])
	})
}
