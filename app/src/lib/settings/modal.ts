// 창 안 대화상자 공통: 떠 있는 동안 뒤쪽 화면이 포커스·클릭을 받지 않게 하고(Tab 으로 뒤의 "저장" 등에 가지 않게),
// 닫히면 대화상자를 열기 전에 포커스가 있던 곳으로 돌려보낸다.

/** Svelte action: 대화상자 바깥 뿌리 요소에 use:modal 로 붙인다 */
export function modal(root: HTMLElement) {
  const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const made: HTMLElement[] = [];
  let node: HTMLElement | null = root;
  while (node && node !== document.body) {
    const parent: HTMLElement | null = node.parentElement;
    if (!parent) break;
    for (const sibling of Array.from(parent.children)) {
      if (sibling !== node && sibling instanceof HTMLElement && !sibling.inert) {
        sibling.inert = true;
        made.push(sibling);
      }
    }
    node = parent;
  }
  return {
    destroy() {
      made.forEach((el) => (el.inert = false));
      // 연 단추가 아직 화면에 있으면 그리로 포커스를 돌린다
      if (opener?.isConnected) opener.focus();
    },
  };
}
