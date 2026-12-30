package main

import (
	"benchmarks/shared"
	"fmt"
)

type triple struct{ a, b, c int64 }

func (t triple) fits(sum int64) bool { return t.a+t.b+t.c == sum }

func search(size, sum int64, found func(triple)) {
	for a := int64(1); a <= size; a++ {
		for b := int64(1); b < a; b++ {
			for c := int64(1); c < b; c++ {
				if t := (triple{a, b, c}); t.fits(sum) {
					found(t)
				}
			}
		}
	}
}

func main() {
	size := int64(shared.Size())
	shared.Run(func() string {
		var total int64
		search(size, size, func(t triple) {
			total = (total + 53*t.a + 2809*t.b + 148877*t.c) % 1000000007
		})
		return fmt.Sprint(total)
	})
}
