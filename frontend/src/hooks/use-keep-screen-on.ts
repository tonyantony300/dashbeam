import { useEffect } from 'react'
import { toastManager } from '@/components/ui/toast'
import { i18n } from '@/i18n'
import { IS_IOS, IS_MOBILE } from '@/lib/platform'
import { invoke } from '@/lib/platform-api'

/**
 * Away for longer than this and a share, transfer or pairing may have dropped.
 * iOS suspends a backgrounded app within seconds; Android keeps it running
 * for a while, so a quick trip to paste a ticket elsewhere isn't flagged.
 */
const BACKGROUND_WARN_MS = IS_IOS ? 10_000 : 120_000

let holders = 0
let hiddenAt: number | null = null
let listening = false

function setScreenOn(enabled: boolean) {
	invoke<void>('plugin:native-utils|set_keep_screen_on', { enabled }).catch(
		(error) => console.warn('Failed to set keep-screen-on:', error)
	)
}

/**
 * A phone suspends the app once its screen locks or another app comes to the
 * front, so whatever is waiting on the network stops.
 */
function onVisibilityChange() {
	if (document.visibilityState === 'hidden') {
		hiddenAt = holders > 0 ? Date.now() : null
		return
	}
	const awayMs = hiddenAt === null ? 0 : Date.now() - hiddenAt
	hiddenAt = null
	if (holders === 0) return
	setScreenOn(true)
	if (awayMs > BACKGROUND_WARN_MS) {
		toastManager.add({
			title: i18n.t('common:mobileKeepOpen.backgroundTitle'),
			description: i18n.t('common:mobileKeepOpen.backgroundDescription'),
			type: 'warning',
		})
	}
}

/**
 * Keeps a phone's screen on while `active`. Holders are counted, so a share
 * screen and a pairing dialog open together don't release each other.
 * No-op off mobile.
 */
export function useKeepScreenOn(active: boolean): void {
	useEffect(() => {
		if (!active || !IS_MOBILE) return
		if (!listening) {
			document.addEventListener('visibilitychange', onVisibilityChange)
			listening = true
		}
		holders += 1
		if (holders === 1) setScreenOn(true)
		return () => {
			holders -= 1
			if (holders === 0) {
				hiddenAt = null
				setScreenOn(false)
			}
		}
	}, [active])
}
