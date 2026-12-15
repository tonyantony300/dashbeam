import type { LucideIcon } from 'lucide-react'
import { Laptop, Monitor, Smartphone, Tablet, Terminal } from 'lucide-react'

export function deviceTypeIcon(
	deviceType: string | undefined | null
): LucideIcon {
	switch ((deviceType ?? '').toLowerCase()) {
		case 'laptop':
			return Laptop
		case 'desktop':
			return Monitor
		case 'tablet':
			return Tablet
		case 'phone':
			return Smartphone
		case 'cli':
		case 'agent':
			return Terminal
		default:
			return Monitor
	}
}
