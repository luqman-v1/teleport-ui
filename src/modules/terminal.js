import { state } from './state.js'
import { escapeHtml, showToast } from './utils.js'
import { invoke } from '@tauri-apps/api/core'
import { clearAuthRequired } from './notifications.js'

export function getOrCreateSession(db) {
    if (!state.sessions[db.id]) {
        const tDiv = document.createElement('div')
        tDiv.className = 'terminal-output'
        tDiv.style.display = 'none'
        // Focusable so the log can be scrolled with the keyboard
        tDiv.tabIndex = 0
        tDiv.setAttribute('role', 'log')
        tDiv.setAttribute('aria-label', `Logs for ${db.label}`)
        
        const container = document.querySelector('.terminal-container')
        const inputOverlay = document.getElementById('inputOverlay')
        if (container && inputOverlay) {
            container.insertBefore(tDiv, inputOverlay)
        }

        state.sessions[db.id] = {
            dbId: db.id,
            isRunning: false,
            terminalDiv: tDiv,
            port: db.port || '6666',
            unlisten: null,
            timerStart: null,
            timerInterval: null,
            streamBuffer: '',
            sessionGen: 0,
        }
    }
    return state.sessions[db.id]
}

export function appendTerminal(sess, html) {
    if (!sess.terminalDiv) return
    sess.terminalDiv.insertAdjacentHTML('beforeend', html)
    // Smooth scroll to bottom
    requestAnimationFrame(() => {
        sess.terminalDiv.scrollTo({
            top: sess.terminalDiv.scrollHeight,
            behavior: 'smooth'
        })
    })
}

let submitAction = null
let activeSess = null
const pendingPrompts = []

export function showInputModal(title, type = 'password', sess) {
    pendingPrompts.push({ title, type, sess })
    if (!submitAction) openNextPrompt()
}

// One overlay serves all sessions, so concurrent prompts wait their turn instead of replacing each other
function openNextPrompt() {
    // A session that closed while its prompt waited has nothing left to answer
    const [current, ...rest] = pendingPrompts.splice(0).filter(p => p.sess.isRunning)
    pendingPrompts.push(...rest)
    if (!current) return

    const { title, type, sess } = current
    const inputOverlay = document.getElementById('inputOverlay')
    const terminalInput = document.getElementById('terminalInput')

    document.getElementById('inputPromptLabel').textContent = title
    terminalInput.type = type
    terminalInput.value = ''
    inputOverlay.classList.add('active')
    activeSess = sess

    // Slight delay so the animation completes before focus
    setTimeout(() => terminalInput.focus(), 100)

    submitAction = async () => {
        const val = terminalInput.value
        submitAction = null
        activeSess = null
        inputOverlay.classList.remove('active')

        try {
            await invoke('send_input', { dbId: sess.dbId, input: val + '\r' })
        } catch (err) {
            console.error('Send input failed:', err)
            showToast('Failed to send input', 'error')
        }

        const echo = type === 'password' ? '●●●●●●●●\n' : escapeHtml(val) + '\n'
        appendTerminal(sess, `<span class="terminal-line-warn">${echo}</span>`)
        clearAuthRequired(sess.dbId)
        openNextPrompt()
    }
}

export function setupTerminalInput() {
    document.getElementById('submitInputBtn').addEventListener('click', () => {
        if (submitAction) submitAction()
    })

    document.getElementById('terminalInput').addEventListener('keypress', (e) => {
        if (e.key === 'Enter' && submitAction) submitAction()
    })
}

export function closeTerminalInput() {
    const inputOverlay = document.getElementById('inputOverlay')
    if (inputOverlay && inputOverlay.classList.contains('active')) {
        inputOverlay.classList.remove('active')
        const sess = activeSess
        submitAction = null
        activeSess = null
        if (sess) {
            clearAuthRequired(sess.dbId)
            appendTerminal(sess, '\n<span class="terminal-line-warn">=> [Input cancelled. tsh is still waiting, Disconnect to stop it]\n</span>')
        }
        openNextPrompt()
        return true
    }
    return false
}
