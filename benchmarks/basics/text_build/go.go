package main

import (
	"benchmarks/shared"
	"fmt"
	"strings"
)

type order struct {
	id       int64
	customer string
	total    int64
}

func line(o order) string {
	return fmt.Sprintf("order %d of %s: %d.%02d EUR", o.id, o.customer, o.total/100, o.total%100)
}

func main() {
	var orders []order
	for _, number := range shared.Numbers(shared.Size(), 100000) {
		orders = append(orders, order{number, fmt.Sprintf("customer %d", number%100), number * 7})
	}
	shared.Run(func() string {
		lines := make([]string, len(orders))
		for i, o := range orders {
			lines[i] = line(o)
		}
		return fmt.Sprint(len(strings.Join(lines, "\n")))
	})
}
