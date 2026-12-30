use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy)]
struct Vector {
    x: f64,
    y: f64,
    z: f64,
}

impl Add for Vector {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self {
            x: self.x + other.x,
            y: self.y + other.y,
            z: self.z + other.z,
        }
    }
}

impl Sub for Vector {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self {
            x: self.x - other.x,
            y: self.y - other.y,
            z: self.z - other.z,
        }
    }
}

impl Mul<f64> for Vector {
    type Output = Self;
    fn mul(self, factor: f64) -> Self {
        Self {
            x: self.x * factor,
            y: self.y * factor,
            z: self.z * factor,
        }
    }
}

impl Vector {
    fn square(self) -> f64 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }
}

#[derive(Clone, Copy)]
struct Body {
    place: Vector,
    speed: Vector,
    mass: f64,
}

fn body(number: usize) -> Body {
    let far = number as f64;
    Body {
        place: Vector {
            x: far * 5.0,
            y: far * -1.5,
            z: far * 0.25,
        },
        speed: Vector {
            x: far * 0.1,
            y: 1.0 / (far + 1.0),
            z: far * -0.01,
        },
        mass: 40.0 / (far * far * 10.0 + 1.0),
    }
}

fn advance(bodies: &mut [Body], step: f64) {
    for first in 0..bodies.len() {
        for second in first + 1..bodies.len() {
            let (one, other) = (bodies[first], bodies[second]);
            let way = one.place - other.place;
            let distance = way.square();
            let force = step / (distance * distance.sqrt());
            bodies[first].speed = one.speed - way * (other.mass * force);
            bodies[second].speed = other.speed + way * (one.mass * force);
        }
    }
    for body in bodies {
        body.place = body.place + body.speed * step;
    }
}

fn energy(bodies: &[Body]) -> f64 {
    let mut energy = 0.0;
    for (at, body) in bodies.iter().enumerate() {
        energy += body.mass * body.speed.square() / 2.0;
        for other in &bodies[at + 1..] {
            energy -= body.mass * other.mass / (body.place - other.place).square().sqrt();
        }
    }
    energy
}

fn main() {
    let size = rounds::size();
    rounds::run(|| {
        let mut bodies: Vec<Body> = (0..5).map(body).collect();
        for _ in 0..size {
            advance(&mut bodies, 0.001);
        }
        format!("{:.6}", energy(&bodies))
    });
}
