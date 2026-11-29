type Theme = "purple" | "autumn";
const CURRENT_THEME: Theme = "purple";

const themes = {
  purple: {
    primaryColor: "#9575CD",
    light: {
      text: "#4A148C",
      background: "#F3E5F5",
      card: "#FDFBFF",
      icon: "#9575CD",
    },
    secondary: "#7E57C2",
    gray: "#E1BEE7",
    required: "#7E57C2",
    textOnPrimary: "#FFFFFF",
  },
  autumn: {
    primaryColor: "#D2691E",
    light: {
      text: "#5D4037",
      background: "#FFF8E1",
      card: "#FFFDF3",
      icon: "#D2691E",
    },
    secondary: "#E65100",
    gray: "#D7CCC8",
    required: "#E65100",
    textOnPrimary: "#FFF8E1",
  },
};

const selectedTheme = themes[CURRENT_THEME];

export const Colors = {
  light: selectedTheme.light,
  primary: selectedTheme.primaryColor,
  secondary: selectedTheme.secondary,
  white: "#fff",
  black: "#000",
  gray: selectedTheme.gray,
  required: selectedTheme.required,
  textOnPrimary: selectedTheme.textOnPrimary,
} as const;
