#!/usr/bin/env node
import { readFileSync } from 'node:fs'

const DEFAULT_FILE = 'site/src/lib/releases.json'

function die(message) {
  console.error(`release-notes: ${message}`)
  process.exit(1)
}

function versionParts(version) {
  return version.split('.').map(Number)
}

function compareVersions(a, b) {
  const left = versionParts(a)
  const right = versionParts(b)
  for (let i = 0; i < Math.max(left.length, right.length); i++) {
    const diff = (left[i] ?? 0) - (right[i] ?? 0)
    if (diff !== 0) return diff
  }
  return 0
}

function validateRelease(release, index) {
  if (typeof release !== 'object' || release === null || Array.isArray(release)) {
    die(`entry ${index + 1} is not an object`)
  }
  const { product, version, date, title, items } = release
  if (product !== 'android' && product !== 'desktop') die(`entry ${index + 1} has an unknown product`)
  if (typeof version !== 'string' || typeof date !== 'string' || typeof title !== 'string') {
    die(`entry ${index + 1} needs version, date and title strings`)
  }
  if (!Array.isArray(items) || items.some((item) => typeof item !== 'string')) {
    die(`entry ${index + 1} needs an items string array`)
  }
  if (product === 'android' && !/^0\.2\.\d+$/.test(version)) die(`${product} ${version} is not a 0.2.N version`)
  if (product === 'desktop' && !/^\d+\.\d+\.\d+$/.test(version)) die(`${product} ${version} is not a major.minor.patch version`)
  if (!/^\d{4}-\d{2}-\d{2}$/.test(date) || Number.isNaN(Date.parse(date))) die(`${product} ${version} has no usable date`)
  if (!title.trim() || items.length === 0) die(`${product} ${version} needs a title and at least one line`)
  for (const line of [title, ...items]) {
    if (/[\u2013\u2014\u2018\u2019\u201c\u201d]/.test(line)) die(`${product} ${version} has a dash or curly quote in "${line}"`)
  }
}

function validateReleases(list) {
  if (!Array.isArray(list)) die('expected an array')
  if (list.length === 0) die('at least one entry is required')
  const seen = new Set()
  const previousByProduct = new Map()
  let previousDate = ''
  list.forEach((release, index) => {
    validateRelease(release, index)
    const key = `${release.product} ${release.version}`
    if (seen.has(key)) die(`${key} appears twice`)
    seen.add(key)
    const previousVersion = previousByProduct.get(release.product)
    if (previousVersion && compareVersions(release.version, previousVersion) >= 0) {
      die(`${key} is out of order, newest first`)
    }
    previousByProduct.set(release.product, release.version)
    if (previousDate && release.date > previousDate) die(`${key} is dated after the entry above it`)
    previousDate = release.date
  })
  return list
}

function load(file) {
  try {
    return validateReleases(JSON.parse(readFileSync(file, 'utf8')))
  } catch (error) {
    if (error instanceof SyntaxError) die(`${file} is not valid JSON`)
    throw error
  }
}

function findNote(list, product, version) {
  const note = list.find((release) => release.product === product && release.version === version)
  if (!note) die(`no ${product} ${version} entry`)
  return note
}

function releaseBody(note) {
  const items = note.items.map((item) => `- ${item}`).join('\n')
  return `## ${note.title}\n\n${items}\n`
}

const [command, ...args] = process.argv.slice(2)

if (command === 'validate') {
  const file = args[0] ?? DEFAULT_FILE
  load(file)
  console.log(`release notes: ${file} is valid`)
} else if (command === 'body') {
  const [product, version, file = DEFAULT_FILE] = args
  if (!product || !version) die('usage: release-notes.mjs body <product> <version> [file]')
  process.stdout.write(releaseBody(findNote(load(file), product, version)))
} else if (command === 'has') {
  const [product, version, file = DEFAULT_FILE] = args
  if (!product || !version) die('usage: release-notes.mjs has <product> <version> [file]')
  findNote(load(file), product, version)
} else {
  console.error('usage: release-notes.mjs validate [file]')
  console.error('       release-notes.mjs body <product> <version> [file]')
  console.error('       release-notes.mjs has <product> <version> [file]')
  process.exit(2)
}
