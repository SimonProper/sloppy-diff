import { formatPrice } from './format';

export interface Item {
	id: string;
	price: number;
	qty: number;
}

export function subtotal(items: Item[]): number {
	return items.reduce((total, item) => total + item.price * item.qty, 0);
}

export function describe(items: Item[]) {
	return `${items.length} items, ${formatPrice(subtotal(items))}`;
}
