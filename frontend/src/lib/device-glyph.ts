import { Display, Smartphone } from '@gravity-ui/icons'
import type { GravityIcon } from '@/components/ds/icon'

/** Computers = Display, phones and tablets = Smartphone (DESIGN.md §3). */
export function deviceGlyph(
	deviceType: string | null | undefined
): GravityIcon {
	const type = (deviceType ?? '').toLowerCase()
	return type === 'phone' || type === 'tablet' ? Smartphone : Display
}
