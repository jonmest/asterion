package main

import (
	"benchmarks/shared"
	"fmt"
	"iter"
)

type node struct {
	left, right *node
	value       int64
}

func tree(depth int64) *node {
	if depth == 0 {
		return nil
	}
	part := tree(depth - 1)
	return &node{part, part, depth}
}

func (n *node) all() iter.Seq[int64] {
	return func(yield func(int64) bool) { n.push(yield) }
}

func (n *node) push(yield func(int64) bool) bool {
	return n == nil || n.left.push(yield) && yield(n.value) && n.right.push(yield)
}

func sumUntil(tree *node, limit int64) int64 {
	var sum int64
	for number := range tree.all() {
		sum += number
		if sum >= limit {
			break
		}
	}
	return sum
}

func main() {
	depth := int64(shared.Size())
	tree := tree(depth)
	limit := int64(3) << (depth - 1)
	shared.Run(func() string { return fmt.Sprint(sumUntil(tree, limit)) })
}
