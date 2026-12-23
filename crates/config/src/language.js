((languages) => {
    const tag = navigator.language.toLowerCase();
    const parts = tag.split('-');
    const shorter = parts.map((_, cut) => parts.slice(0, parts.length - cut).join('-'));
    return languages[[tag, `${parts[0]}-${parts[parts.length - 1]}`, ...shorter].find((tag) => languages[tag])];
})
