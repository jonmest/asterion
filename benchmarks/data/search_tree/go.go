package main

import (
	"benchmarks/shared"
	"fmt"
)

type node struct {
	left, right *node
	key         int64
	height      int
}

func (n *node) tall() int {
	if n == nil {
		return 0
	}
	return n.height
}

func (n *node) measure() {
	n.height = max(n.left.tall(), n.right.tall()) + 1
}

func (n *node) turnedRight() *node {
	left := n.left
	n.left = left.right
	n.measure()
	left.right = n
	left.measure()
	return left
}

func (n *node) turnedLeft() *node {
	right := n.right
	n.right = right.left
	n.measure()
	right.left = n
	right.measure()
	return right
}

// The node, turned if one side is higher than the other by two.
func (n *node) balanced() *node {
	if n.left.tall() > n.right.tall()+1 {
		if n.left.right.tall() > n.left.left.tall() {
			n.left = n.left.turnedLeft()
		}
		return n.turnedRight()
	}
	if n.right.tall() > n.left.tall()+1 {
		if n.right.left.tall() > n.right.right.tall() {
			n.right = n.right.turnedRight()
		}
		return n.turnedLeft()
	}
	n.measure()
	return n
}

func (n *node) insert(key int64) *node {
	switch {
	case n == nil:
		return &node{key: key, height: 1}
	case key < n.key:
		n.left = n.left.insert(key)
	case key > n.key:
		n.right = n.right.insert(key)
	default:
		return n
	}
	return n.balanced()
}

func (n *node) contains(key int64) bool {
	for n != nil && n.key != key {
		if key < n.key {
			n = n.left
		} else {
			n = n.right
		}
	}
	return n != nil
}

func main() {
	numbers := shared.Numbers(shared.Size(), 1000000)
	shared.Run(func() string {
		var tree *node
		for _, number := range numbers {
			tree = tree.insert(number)
		}
		found := 0
		for _, number := range numbers {
			if tree.contains(number + 1) {
				found++
			}
		}
		return fmt.Sprintf("%d/%d", tree.tall(), found)
	})
}
