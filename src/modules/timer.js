import { state } from './state.js'

// One #timerDisplay serves every session, so only the session on screen may touch it.
function isViewed(sess) {
    return state.currentDb?.id === sess.dbId
}

export function startTimer(sess) {
    clearInterval(sess.timerInterval)
    // Stale 'closed' events compare against this generation
    sess.sessionGen = (sess.sessionGen || 0) + 1

    sess.timerStart = Date.now()
    sess.timerInterval = setInterval(() => updateTimerDisplay(sess), 1000)
    if (isViewed(sess)) showTimerEl(true)
    updateTimerDisplay(sess)
}

export function stopTimer(sess) {
    if (sess.timerInterval) {
        clearInterval(sess.timerInterval)
        sess.timerInterval = null
    }
    sess.timerStart = null
    if (isViewed(sess)) showTimerEl(false)
}

export function showTimerEl(show) {
    const timerEl = document.getElementById('connectTimer')
    if (timerEl) timerEl.style.display = show ? 'flex' : 'none'
}

export function updateTimerDisplay(sess) {
    const el = document.getElementById('timerDisplay')
    if (!el || !sess.timerStart || !isViewed(sess)) return
    el.textContent = formatElapsed(Math.floor((Date.now() - sess.timerStart) / 1000))
}

function formatElapsed(totalSeconds) {
    const pad = n => String(n).padStart(2, '0')
    const hours = Math.floor(totalSeconds / 3600)
    const mins = Math.floor((totalSeconds % 3600) / 60)
    const secs = totalSeconds % 60
    return hours > 0 ? `${hours}:${pad(mins)}:${pad(secs)}` : `${pad(mins)}:${pad(secs)}`
}
