package main

import (
	"benchmarks/shared"
	"fmt"
)

type node struct{ left, right *node }

func tree(depth int) *node {
	if depth == 0 {
		return &node{}
	}
	return &node{tree(depth - 1), tree(depth - 1)}
}

func (n *node) leaves() int64 {
	if n.left == nil {
		return 1
	}
	return n.left.leaves() + n.right.leaves()
}

func main() {
	depth := shared.Size()
	kept := tree(depth)
	shared.Run(func() string {
		sum := kept.leaves()
		for less := range 8 {
			sum += tree(depth - less%3).leaves()
		}
		return fmt.Sprint(sum)
	})
}
