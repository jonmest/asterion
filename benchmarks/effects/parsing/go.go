package main

import (
	"benchmarks/shared"
	"fmt"
	"io"
)

// Rows of dollar signs that get longer, each with a line end after it.
type input struct{ rows, row, left int64 }

func (i *input) ReadRune() (rune, int, error) {
	if i.row > i.rows {
		return 0, 0, io.EOF
	}
	if i.left == 0 {
		i.row++
		i.left = i.row
		return '\n', 1, nil
	}
	i.left--
	return '$', 1, nil
}

func parse(in io.RuneReader, found func(int64)) {
	var count int64
	for {
		next, _, err := in.ReadRune()
		if err != nil {
			return
		}
		switch next {
		case '$':
			count++
		case '\n':
			found(count)
			count = 0
		default:
			return
		}
	}
}

func main() {
	size := int64(shared.Size())
	shared.Run(func() string {
		var sum int64
		parse(&input{rows: size}, func(count int64) { sum += count })
		return fmt.Sprint(sum)
	})
}
