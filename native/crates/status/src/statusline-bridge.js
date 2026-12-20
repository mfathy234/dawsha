'use strict'
const fs = require('fs')
const path = require('path')
const cp = require('child_process')

const chunks = []
process.stdin.on('data', (chunk) => chunks.push(chunk))
process.stdin.on('end', () => {
  const input = Buffer.concat(chunks)
  const config = readConfig()
  save(input.toString('utf8'), config)
  passThrough(input, config)
})
process.stdin.on('error', () => process.exit(0))

function readConfig() {
  try {
    return JSON.parse(fs.readFileSync(path.join(__dirname, '