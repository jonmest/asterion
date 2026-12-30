import { run, size } from "../../shared/rounds.js";

function bodyOf(far) {
  return {
    x: far * 5.0,
    y: far * -1.5,
    z: far * 0.25,
    vx: far * 0.1,
    vy: 1.0 / (far + 1.0),
    vz: far * -0.01,
    mass: 40.0 / (far * far * 10.0 + 1.0),
  };
}

function advance(bodies, step) {
  for (let first = 0; first < bodies.length; first++) {
    const one = bodies[first];
    for (let second = first + 1; second < bodies.length; second++) {
      const other = bodies[second];
      const x = one.x - other.x;
      const y = one.y - other.y;
      const z = one.z - other.z;
      const distance = x * x + y * y + z * z;
      const force = step / (distance * Math.sqrt(distance));
      one.vx -= x * (other.mass * force);
      one.vy -= y * (other.mass * force);
      one.vz -= z * (other.mass * force);
      other.vx += x * (one.mass * force);
      other.vy += y * (one.mass * force);
      other.vz += z * (one.mass * force);
    }
  }
  for (const body of bodies) {
    body.x += body.vx * step;
    body.y += body.vy * step;
    body.z += body.vz * step;
  }
}

function energy(bodies) {
  let energy = 0;
  bodies.forEach((body, at) => {
    energy += (body.mass * (body.vx * body.vx + body.vy * body.vy + body.vz * body.vz)) / 2;
    for (const other of bodies.slice(at + 1)) {
      const x = body.x - other.x;
      const y = body.y - other.y;
      const z = body.z - other.z;
      energy -= (body.mass * other.mass) / Math.sqrt(x * x + y * y + z * z);
    }
  });
  return energy;
}

run(() => {
  const bodies = [0, 1, 2, 3, 4].map(bodyOf);
  for (let round = 0; round < size; round++) advance(bodies, 0.001);
  return energy(bodies).toFixed(6);
});
