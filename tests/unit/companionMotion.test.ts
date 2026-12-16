import { describe, expect, it } from 'vitest'
import { bodyMoving, clamp, easeLook, EYE_REACH, headTilt, hop, lookSettled, lookVector, MAX_TILT_DEGREES, newBody, settle, squashScale, squish, stepBody } from '../../src/shared/companionMotion'

const head = { x: 100, y: 100 }

describe('companion eye tracking', () => {
  it('looks straight ahead without a cursor or when the cursor is on the head', () => {
    expect(lookVector(null, head)).toEqual({ x: 0, y: 0 })
    expect(lookVector({ x: 100, y: 100 }, head)).toEqual({ x: 0, y: 0 })
  })

  it('turns the eyes towards the cursor in every direction', () => {
    expect(lookVector({ x: 400, y: 100 }, head).x).toBeCloseTo(EYE_REACH)
    expect(lookVector({ x: -300, y: 100 }, head).x).toBeCloseTo(-EYE_REACH)
    expect(lookVector({ x: 100, y: 900 }, head).y).toBeCloseTo(EYE_REACH)
    expect(lookVector({ x: 100, y: -900 }, head).y).toBeCloseTo(-EYE_REACH)
  })

  it('never turns the eyes farther than their reach, however far the cursor is', () => {
    const far = lookVector({ x: 5000, y: 5000 }, head)
    expect(Math.hypot(far.x, far.y)).toBeCloseTo(EYE_REACH)
  })

  it('eases the eyes towards the middle when the cursor is close', () => {
    const near = lookVector({ x: 130, y: 100 }, head)
    expect(near.x).toBeGreaterThan(0)
    expect(near.x).toBeLessThan(EYE_REACH)
  })

  it('tilts the head a little towards the cursor and no more than the limit', () => {
    expect(headTilt(null, head, 500)).toBe(0)
    expect(headTilt({ x: 350, y: 100 }, head, 500)).toBeCloseTo(MAX_TILT_DEGREES / 2)
    expect(headTilt({ x: -9000, y: 100 }, head, 500)).toBe(-MAX_TILT_DEGREES)
  })

  it('eases look values, jumps straight there with reduced motion, and knows when it is done', () => {
    const half = easeLook({ x: 0, y: 0 }, { x: 4, y: 0 }, 1 / 60, false)
    expect(half.x).toBeGreaterThan(0)
    expect(half.x).toBeLessThan(4)
    expect(easeLook({ x: 0, y: 0 }, { x: 4, y: 2 }, 1 / 60, true)).toEqual({ x: 4, y: 2 })
    expect(lookSettled({ x: 1, y: 1 }, { x: 1.01, y: 1 })).toBe(true)
    expect(lookSettled({ x: 0, y: 0 }, { x: 1, y: 0 })).toBe(false)
  })
})

function run(body = newBody(0, 0), target = { x: 200, y: 0 }, reduced = false, seconds = 4) {
  let current = body
  for (let i = 0; i < seconds * 60; i++) current = stepBody(current, target, 1 / 60, reduced, false)
  return current
}

describe('companion spring body', () => {
  it('springs to its target, overshooting a little, and comes to rest', () => {
    let body = newBody(0, 0)
    let peak = 0
    for (let i = 0; i < 240; i++) { body = stepBody(body, { x: 200, y: 0 }, 1 / 60, false, false); peak = Math.max(peak, body.x) }
    expect(peak).toBeGreaterThan(200)
    expect(settle(body, { x: 200, y: 0 })).toMatchObject({ x: 200, y: 0, vx: 0, sq: 0 })
    expect(bodyMoving(settle(body, { x: 200, y: 0 }), { x: 200, y: 0 })).toBe(false)
  })

  it('has no frames to run once at rest, and needs them while moving or hopping', () => {
    const rest = newBody(10, 10)
    expect(bodyMoving(rest, { x: 10, y: 10 })).toBe(false)
    expect(bodyMoving(rest, { x: 80, y: 10 })).toBe(true)
    expect(bodyMoving(hop(rest, 400, false), { x: 10, y: 10 })).toBe(true)
  })

  it('hops with a stretch, lands with a squash, and ignores a hop while in the air', () => {
    const up = hop(newBody(0, 0), 500, false)
    expect(up.vz).toBe(500)
    expect(hop({ ...up, z: 20 }, 900, false).vz).toBe(500)
    let body = up
    let highest = 0
    let squashed = false
    let stretched = false
    for (let i = 0; i < 120; i++) { body = stepBody(body, { x: 0, y: 0 }, 1 / 60, false, false); highest = Math.max(highest, body.z); squashed ||= body.sq > 0.005; stretched ||= body.sq < -0.05 }
    expect(highest).toBeGreaterThan(30)
    expect(stretched).toBe(true)
    expect(squashed).toBe(true)
    expect(body.z).toBe(0)
  })

  it('does not bounce, squash or lean with reduced motion', () => {
    expect(hop(newBody(0, 0), 500, true).vz).toBe(0)
    expect(squish(newBody(0, 0), 0.3, true).vsq).toBe(0)
    const body = run(newBody(0, 0), { x: 300, y: 0 }, true, 1)
    expect(body).toMatchObject({ sq: 0, lean: 0, earL: 0, earR: 0 })
  })

  it('lifts when held and does not integrate the position', () => {
    let body = { ...newBody(50, 60), vx: 300 }
    for (let i = 0; i < 30; i++) body = stepBody(body, { x: 500, y: 500 }, 1 / 60, false, true)
    expect(body.x).toBe(50)
    expect(body.y).toBe(60)
    expect(body.z).toBeGreaterThan(15)
  })

  it('keeps squash and stretch volume-ish and clamps values', () => {
    expect(squashScale(0)).toEqual({ sx: 1, sy: 1 })
    const squashed = squashScale(0.2)
    expect(squashed.sx).toBeGreaterThan(1)
    expect(squashed.sy).toBeLessThan(1)
    expect(clamp(5, 0, 3)).toBe(3)
  })
})
