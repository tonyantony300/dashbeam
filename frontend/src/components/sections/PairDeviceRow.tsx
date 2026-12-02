import { PlusIcon } from '@phosphor-icons/react'
import type { ReactNode } from 'react'
import { useTranslation } from '@/i18n'
import { ListRow } from './ListRow'

/** Same tile as a device, for the add actions at the end of a list. */
export function ActionTile({ icon }: { icon: ReactNode }) {
	return (
		<span className="grid size-10 shrink-0 place-items-center rounded-xl border border-dashed text-muted-foreground [&_svg]:size-5">
			{icon}
		</span>
	)
}

/** The "Pair a device" action row, shared by Send and Settings. */
export function PairDeviceRow({ onClick }: { onClick: () => void }) {
	const { t } = useTranslation()
	return (
		<ListRow
			icon={<ActionTile icon={<PlusIcon />} />}
			title={t('common:sendScreen.pairDevice')}
			onClick={onClick}
		/>
	)
}
