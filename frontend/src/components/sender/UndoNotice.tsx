import { useEffect, useRef } from 'react'
import { useTranslation } from '../../i18n/react-i18next-compat'
import { Button } from '../ui/button'

interface UndoNoticeProps {
	message: string
	onUndo: () => void
	/** Set when the control that had focus no longer exists. */
	focusOnMount?: boolean
}

export function UndoNotice({ message, onUndo, focusOnMount }: UndoNoticeProps) {
	const { t } = useTranslation()
	const buttonRef = useRef<HTMLButtonElement>(null)

	useEffect(() => {
		if (focusOnMount) buttonRef.current?.focus()
	}, [focusOnMount])

	return (
		<div className="flex min-w-0 items-center justify-center gap-2 text-sm text-muted-foreground">
			<span role="status" className="truncate">
				{message}
			</span>
			<Button
				ref={buttonRef}
				type="button"
				variant="outline"
				size="sm"
				onClick={onUndo}
			>
				{t('common:undo')}
			</Button>
		</div>
	)
}
