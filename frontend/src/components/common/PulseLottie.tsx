import { useLottie } from 'lottie-react'
import { useMemo } from 'react'
import pulseAnimationOriginal from '../../assets/pulse.json'

function modifyAnimationColor(animationData: any, color: number[]) {
	const cloned = JSON.parse(JSON.stringify(animationData))

	if (cloned.assets?.[0]?.layers) {
		cloned.assets[0].layers.forEach((layer: any) => {
			if (layer.shapes) {
				layer.shapes.forEach((shape: any) => {
					if (shape.it) {
						shape.it.forEach((item: any) => {
							if (item.ty === 'fl' && item.c && item.c.k) {
								item.c.k = color
							}
						})
					}
				})
			}
		})
	}

	return cloned
}

export default function PulseLottie({ isActive }: { isActive: boolean }) {
	const animationData = useMemo(() => {
		let color: number[]

		if (isActive) {
			// Active transfer or active connections: green
			color = [37 / 255, 211 / 255, 101 / 255, 0.687]
		} else {
			// Waiting/idle: gray
			color = [183 / 255, 183 / 255, 183 / 255, 1]
		}

		return modifyAnimationColor(pulseAnimationOriginal, color)
	}, [isActive])

	const { View } = useLottie({
		animationData,
		loop: true,
		autoplay: true,
		style: { width: '100%', height: '100%' },
	})

	return View
}
