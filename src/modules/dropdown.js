const CHEVRON = '<svg class="dropdown-chevron" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="6 9 12 15 18 9"/></svg>'
const CHECK = '<svg class="dropdown-check" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="20 6 9 17 4 12"/></svg>'

// The native <select> popup is drawn by the OS and cannot follow the design system.
// The <select> stays in the DOM as the source of truth, so callers keep reading select.value.
export function setupDropdowns() {
    document.querySelectorAll('select[data-dropdown]').forEach(enhanceSelect)
}

function enhanceSelect(select) {
    const options = [...select.options]
    const wrapper = document.createElement('div')
    wrapper.className = 'dropdown'

    const trigger = document.createElement('button')
    trigger.type = 'button'
    trigger.id = `${select.id}Trigger`
    trigger.className = 'dropdown-trigger'
    trigger.setAttribute('aria-haspopup', 'listbox')
    trigger.setAttribute('aria-expanded', 'false')
    trigger.innerHTML = `<span class="dropdown-value"></span>${CHEVRON}`

    const menu = document.createElement('ul')
    menu.className = 'dropdown-menu'
    menu.setAttribute('role', 'listbox')
    menu.tabIndex = -1
    menu.hidden = true

    const items = options.map((opt, i) => {
        const li = document.createElement('li')
        li.id = `${select.id}Option${i}`
        li.className = 'dropdown-option'
        li.setAttribute('role', 'option')
        li.dataset.tone = opt.dataset.tone || ''
        li.innerHTML = `<span class="dropdown-option-label"></span>${CHECK}`
        li.firstElementChild.textContent = opt.textContent
        menu.appendChild(li)
        return li
    })

    select.before(wrapper)
    wrapper.append(trigger, menu, select)
    select.hidden = true
    select.tabIndex = -1
    select.setAttribute('aria-hidden', 'true')
    const label = document.querySelector(`label[for="${select.id}"]`)
    if (label) label.htmlFor = trigger.id

    let activeIndex = select.selectedIndex

    const sync = () => {
        activeIndex = select.selectedIndex
        render()
    }
    select.addEventListener('change', sync)
    // form.reset() restores the default option without firing change
    select.form?.addEventListener('reset', () => setTimeout(sync))

    function render() {
        const selected = options[select.selectedIndex]
        trigger.querySelector('.dropdown-value').textContent = selected.textContent
        trigger.dataset.tone = selected.dataset.tone || ''
        items.forEach((li, i) => {
            li.setAttribute('aria-selected', String(i === select.selectedIndex))
            li.classList.toggle('active', i === activeIndex)
        })
        menu.setAttribute('aria-activedescendant', items[activeIndex].id)
    }

    function open() {
        activeIndex = select.selectedIndex
        menu.hidden = false
        trigger.setAttribute('aria-expanded', 'true')
        render()
        menu.focus()
    }

    function close(refocus) {
        if (menu.hidden) return
        menu.hidden = true
        trigger.setAttribute('aria-expanded', 'false')
        if (refocus) trigger.focus()
    }

    function choose(index) {
        if (index !== select.selectedIndex) {
            select.selectedIndex = index
            select.dispatchEvent(new Event('change', { bubbles: true }))
        }
        activeIndex = index
        render()
        close(true)
    }

    function move(index) {
        activeIndex = Math.max(0, Math.min(items.length - 1, index))
        render()
        items[activeIndex].scrollIntoView({ block: 'nearest' })
    }

    trigger.addEventListener('click', () => (menu.hidden ? open() : close(true)))
    trigger.addEventListener('keydown', (e) => {
        if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
            e.preventDefault()
            open()
        }
    })

    menu.addEventListener('keydown', (e) => {
        switch (e.key) {
            case 'ArrowDown': e.preventDefault(); move(activeIndex + 1); break
            case 'ArrowUp': e.preventDefault(); move(activeIndex - 1); break
            case 'Home': e.preventDefault(); move(0); break
            case 'End': e.preventDefault(); move(items.length - 1); break
            case 'Enter':
            case ' ': e.preventDefault(); choose(activeIndex); break
            case 'Escape':
                // Keep the global Escape handler from also closing a modal or prompt
                e.preventDefault()
                e.stopPropagation()
                close(true)
                break
            case 'Tab': close(false); break
        }
    })

    menu.addEventListener('mousemove', (e) => {
        const index = items.indexOf(e.target.closest('.dropdown-option'))
        if (index >= 0 && index !== activeIndex) {
            activeIndex = index
            render()
        }
    })
    menu.addEventListener('click', (e) => {
        const index = items.indexOf(e.target.closest('.dropdown-option'))
        if (index >= 0) choose(index)
    })

    document.addEventListener('pointerdown', (e) => {
        if (!wrapper.contains(e.target)) close(false)
    })
    menu.addEventListener('focusout', (e) => {
        if (!wrapper.contains(e.relatedTarget)) close(false)
    })

    render()
}
