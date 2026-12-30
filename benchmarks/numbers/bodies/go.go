package main

import (
	"benchmarks/shared"
	"fmt"
	"math"
)

type vector struct{ x, y, z float64 }

func (v vector) plus(o vector) vector        { return vector{v.x + o.x, v.y + o.y, v.z + o.z} }
func (v vector) minus(o vector) vector       { return vector{v.x - o.x, v.y - o.y, v.z - o.z} }
func (v vector) times(factor float64) vector { return vector{v.x * factor, v.y * factor, v.z * factor} }
func (v vector) square() float64             { return v.x*v.x + v.y*v.y + v.z*v.z }

type body struct {
	place, speed vector
	mass         float64
}

func bodyOf(number int) body {
	far := float64(number)
	return body{
		place: vector{far * 5.0, far * -1.5, far * 0.25},
		speed: vector{far * 0.1, 1.0 / (far + 1.0), far * -0.01},
		mass:  40.0 / (far*far*10.0 + 1.0),
	}
}

func advance(bodies []body, step float64) {
	for first := range bodies {
		one := &bodies[first]
		for second := first + 1; second < len(bodies); second++ {
			other := &bodies[second]
			way := one.place.minus(other.place)
			distance := way.square()
			force := step / (distance * math.Sqrt(distance))
			one.speed = one.speed.minus(way.times(other.mass * force))
			other.speed = other.speed.plus(way.times(one.mass * force))
		}
	}
	for at := range bodies {
		b := &bodies[at]
		b.place = b.place.plus(b.speed.times(step))
	}
}

func energy(bodies []body) float64 {
	energy := 0.0
	for at, b := range bodies {
		energy += b.mass * b.speed.square() / 2.0
		for _, other := range bodies[at+1:] {
			energy -= b.mass * other.mass / math.Sqrt(b.place.minus(other.place).square())
		}
	}
	return energy
}

func main() {
	size := shared.Size()
	shared.Run(func() string {
		var bodies []body
		for number := range 5 {
			bodies = append(bodies, bodyOf(number))
		}
		for range size {
			advance(bodies, 0.001)
		}
		return fmt.Sprintf("%.6f", energy(bodies))
	})
}
