import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { interceptLinkClick, location, navigate, pageHref, parseRoute, setQuery } from './router.svelte'

beforeEach(() => {
  history.replaceState({}, '', '/')
  location.path = '/'
  location.search = ''
})
afterEach(() => document.body.replaceChildren())

describe('routes', () => {
  it('builds and parses page URLs', () => {
    expect(pageHref('Books/Fiction')).toBe('/page/Books%2FFiction')
    expect(parseRoute('/page/Books%2FFiction')).toEqual({ name: 'page', title: 'Books/Fiction' })
    expect(parseRoute('/page/50%')).toEqual({ name: 'page', title: '50%' })
    expect(parseRoute('/')).toEqual({ name: 'home' })
    expect(parseRoute('/tasks')).toEqual({ name: 'tasks' })
    expect(parseRoute('/today')).toEqual({ name: 'today' })
    expect(parseRoute('/page/')).toEqual({ name: 'home' })
    expect(parseRoute('/search')).toEqual({ name: 'search', query: '' })
    expect(parseRoute('/search', '?q=a%26b')).toEqual({ name: 'search', query: 'a&b' })
  })

  it('navigates with history and follows back/forward', () => {
    navigate('/page/A')
    expect(location.path).toBe('/page/A')
    expect(window.location.pathname).toBe('/page/A')
    const length = history.length
    navigate('/page/A')
    expect(history.length).toBe(length)

    history.replaceState({}, '', '/page/B')
    window.dispatchEvent(new PopStateEvent('popstate'))
    expect(location.path).toBe('/page/B')
  })
})

describe('setQuery', () => {
  it('keeps the query in the URL without adding history, and leaving clears it', () => {
    navigate('/search')
    const length = history.length
    setQuery('a & b')
    expect(window.location.search).toBe('?q=a%20%26%20b')
    expect(parseRoute(location.path, location.search)).toEqual({ name: 'search', query: 'a & b' })
    expect(history.length).toBe(length)
    navigate('/search') // the Search link starts over
    expect(location.search).toBe('')
    expect(window.location.search).toBe('')

    history.replaceState({}, '', '/search?q=back')
    window.dispatchEvent(new PopStateEvent('popstate'))
    expect(location.search).toBe('?q=back')
    setQuery('')
    expect(window.location.search).toBe('')
  })
})

describe('interceptLinkClick', () => {
  function click(html: string, init: MouseEventInit = {}) {
    document.body.innerHTML = html
    const target = document.body.querySelector('[data-click]') ?? document.body.firstElementChild!
    const event = new MouseEvent('click', { bubbles: true, cancelable: true, button: 0, ...init })
    Object.defineProperty(event, 'target', { value: target })
    return { handled: interceptLinkClick(event), event }
  }

  it('handles plain same-origin link clicks, including on children of links', () => {
    const { handled, event } = click('<a href="/page/X"><span data-click>X</span></a>')
    expect(handled).toBe(true)
    expect(event.defaultPrevented).toBe(true)
    expect(location.path).toBe('/page/X')
  })

  it('ignores modified, non-primary, targeted, external, prevented and non-link clicks', () => {
    expect(click('<a href="/page/X">X</a>', { ctrlKey: true }).handled).toBe(false)
    expect(click('<a href="/page/X">X</a>', { metaKey: true }).handled).toBe(false)
    expect(click('<a href="/page/X">X</a>', { shiftKey: true }).handled).toBe(false)
    expect(click('<a href="/page/X">X</a>', { altKey: true }).handled).toBe(false)
    expect(click('<a href="/page/X">X</a>', { button: 1 }).handled).toBe(false)
    expect(click('<a href="/page/X" target="_blank">X</a>').handled).toBe(false)
    expect(click('<a href="https://example.com/x">X</a>').handled).toBe(false)
    expect(click('<span>no link</span>').handled).toBe(false)

    document.body.innerHTML = '<a href="/page/X">X</a>'
    const event = new MouseEvent('click', { cancelable: true })
    event.preventDefault()
    Object.defineProperty(event, 'target', { value: document.body.firstElementChild })
    expect(interceptLinkClick(event)).toBe(false)
    expect(location.path).toBe('/')
  })
})
