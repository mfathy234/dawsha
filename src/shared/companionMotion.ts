/** The companion's movement maths: eye tracking, head tilt and the spring body. Pure, so it is tested without a DOM. */
export interface MotionPoint { readonly x: number; readonly y: number }

export const clamp = (value: number, low: number, high: number): number => Math.min(high, Math.max(low, value))

/** How far, in SVG-box pixels, the eyes can slide inside the face. */
export const EYE_REACH = 3.8
/** Farther than this and the eyes are fully turned; closer and they ease towards the middle. */
export const EYE_FULL_DISTANCE = 90
export const MAX_TILT_DEGREES = 4

/** Where the pupils sit for a cursor, measured from the head. No cursor means looking straight ahead. */
export function lookVector(cursor: MotionPoint | null, head: MotionPoint, reach = EYE_REACH): MotionPoint {
  if (!cursor) return { x: 0, y: 0 }
  const dx = cursor.x - head.x
  const dy = cursor.y - head.y
  const distance = Math.hypot(dx, dy)
  if (distance < 0.001) return { x: 0, y: 0 }
  const strength = clamp(distance / EYE_FULL_DISTANCE, 0, 1) * reach
  return { x: (dx / distance) * strength, y: (dy / distance) * strength }
}

/** A slight lean of the head towards the cursor, in degrees. */
export function headTilt(cursor: MotionPoint | null, head: MotionPoint, span: number): number {
  if (!cursor) return 0
  return clamp((cursor.x - head.x) / Math.max(span, 1), -1, 1) * MAX_TILT_DEGREES
}

/** Moves a look value a fraction of the way to its target; reduced motion jumps straight there. */
export function easeLook(current: MotionPoint, target: MotionPoint, dt: number, instant: boolean): MotionPoint {
  if (instant) return target
  const amount = Math.min(1, dt * 18)
  return { x: current.x + (target.x - current.x) * amount, y: current.y + (target.y - current.y) * amount }
}

export const lookSettled = (current: MotionPoint, target: MotionPoint): boolean => Math.abs(current.x - target.x) < 0.02 && Math.abs(current.y - target.y) < 0.02

/** Position is the puppy's bottom centre; z is the height of a hop; sq is the squash (positive) or stretch (negative). */
export interface Body {
  x: number; y: number; vx: number; vy: number
  z: number; vz: number
  sq: number; vsq: number
  lean: number; earL: number; earR: number
}

export interface SpringTuning { readonly k: number; readonly c: number }
export const CHIBI_SPRING: SpringTuning = { k: 95, c: 9.5 }
const REDUCED_SPRING: SpringTuning = { k: 520, c: 46 }
const GRAVITY = 1900

export const newBody = (x: number, y: number): Body => ({ x, y, vx: 0, vy: 0, z: 0, vz: 0, sq: 0, vsq: 0, lean: 0, earL: 0, earR: 0 })

/** Adds a vertical velocity to start a hop; ignored mid-air and with reduced motion. */
export function hop(body: Body, velocity: number, reduced: boolean): Body {
  return reduced || body.z > 1 ? body : { ...body, vz: velocity }
}

export function squish(body: Body, amount: number, reduced: boolean): Body {
  return reduced ? body : { ...body, vsq: body.vsq + amount }
}

/** One physics step towards a target; returns a new body. While `held`, the caller positions it and only the squash and lift run. */
export function stepBody(body: Body, target: MotionPoint, dt: number, reduced: boolean, held: boolean, tuning: SpringTuning = CHIBI_SPRING): Body {
  const { k, c } = reduced ? REDUCED_SPRING : tuning
  let { x, y, vx, vy, z, vz, sq, vsq } = body
  if (held) {
    z += (24 - z) * Math.min(1, dt * 14)
    vz = 0
  } else {
    vx += (k * (target.x - x) - c * vx) * dt
    vy += (k * (target.y - y) - c * vy) * dt
    x += vx * dt
    y += vy * dt
    vz -= GRAVITY * dt
    z += vz * dt
    if (z < 0) {
      if (vz < -260) vsq += clamp(-vz / 1600, 0.08, 0.34)
      z = 0
      vz = 0
    }
  }
  const speed = Math.hypot(vx, vy)
  const stretch = reduced ? 0 : -Math.min(speed / 3400, 0.12) - (z > 3 ? Math.min(Math.abs(vz) / 2200, 0.14) : 0)
  vsq += (130 * (stretch - sq) - 13 * vsq) * dt
  sq += vsq * dt
  const lean = reduced ? 0 : body.lean + (clamp(vx * 0.022, -13, 13) - body.lean) * Math.min(1, dt * 12)
  const earL = reduced ? 0 : clamp(-vx * 0.03 - vy * 0.015 - vz * 0.02, -26, 26)
  const earR = reduced ? 0 : clamp(-vx * 0.03 + vy * 0.015 + vz * 0.02, -26, 26)
  return { x, y, vx, vy, z, vz, sq, vsq, lean, earL, earR }
}

/** True while the body still needs frames: moving, in the air, wobbling, or short of its target. */
export function bodyMoving(body: Body, target: MotionPoint): boolean {
  return Math.hypot(body.vx, body.vy) > 2 || Math.hypot(target.x - body.x, target.y - body.y) > 0.4
    || body.z > 0.2 || Math.abs(body.vz) > 1 || Math.abs(body.sq) > 0.002 || Math.abs(body.vsq) > 0.02 || Math.abs(body.lean) > 0.05
}

/** Snaps a body that has all but stopped, so it never idles in a sub-pixel wobble. */
export function settle(body: Body, target: MotionPoint): Body {
  return bodyMoving(body, target) ? body : { ...body, x: target.x, y: target.y, vx: 0, vy: 0, z: 0, vz: 0, sq: 0, vsq: 0, lean: 0, earL: 0, earR: 0 }
}

/** Squash and stretch as the two scale factors, keeping the volume roughly constant. */
export const squashScale = (sq: number): { sx: number; sy: number } => ({ sx: 1 + sq * 0.9, sy: 1 - sq })
