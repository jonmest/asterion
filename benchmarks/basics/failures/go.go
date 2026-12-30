package main

import (
	"benchmarks/shared"
	"errors"
	"fmt"
)

type soldOut struct{ item int64 }

func (problem soldOut) Error() string { return fmt.Sprintf("%d is sold out", problem.item) }

var errTooMany = errors.New("too many")

func inStock(item int64) (int64, error) {
	if item%100 == 99 {
		return 0, soldOut{item}
	}
	return item % 7, nil
}

func price(item int64) (int64, error) {
	count, err := inStock(item)
	if err != nil {
		return 0, err
	}
	if count > 6 {
		return 0, errTooMany
	}
	return count*3 + 1, nil
}

func sum(size int64) (sum, missing int64) {
	for item := range size {
		price, err := price(item)
		var gone soldOut
		switch {
		case err == nil:
			sum += price
		case errors.As(err, &gone):
			missing += gone.item % 10
		default:
			missing++
		}
	}
	return sum, missing
}

func main() {
	size := int64(shared.Size())
	shared.Run(func() string {
		sum, missing := sum(size)
		return fmt.Sprintf("%d/%d", sum, missing)
	})
}
