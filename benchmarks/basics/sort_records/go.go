package main

import (
	"benchmarks/shared"
	"cmp"
	"fmt"
	"slices"
	"strings"
)

type person struct {
	id   int64
	name string
	age  int64
}

func main() {
	var people []person
	for _, id := range shared.Numbers(shared.Size(), 1000000) {
		people = append(people, person{id, fmt.Sprintf("name %d", id%1000), id % 80})
	}
	shared.Run(func() string {
		sorted := slices.Clone(people)
		slices.SortStableFunc(sorted, func(one, other person) int {
			return cmp.Or(cmp.Compare(one.age, other.age), strings.Compare(one.name, other.name))
		})
		var sum int64
		for _, p := range sorted {
			sum = (sum*31 + p.age + int64(len(p.name))) % 1000003
		}
		return fmt.Sprint(sum)
	})
}
